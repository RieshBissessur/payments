//! In-memory account balances and transaction history.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use crate::models::{
    Account, Amount, ClientId, HistoryEntry, LedgerKind, Transaction, TransactionId,
    TransactionKind,
};

/// Whether a transaction changed the balances.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Transaction was applied.
    Applied,
    /// Transaction was ignored.
    Ignored(Reason),
}

/// Why a transaction was ignored.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// Transaction ID was already used.
    Duplicate,
    /// Account is locked.
    Locked,
    /// Withdrawal exceeds available funds.
    InsufficientFunds,
    /// Referenced transaction was never processed.
    UnknownTx,
    /// Referenced account does not exist.
    UnknownAccount(ClientId),
    /// A monetary transaction had a missing or non-positive amount.
    InvalidAmount,
    /// Dispute-class row referenced another client's transaction.
    TransactionNotOwned {
        /// Referenced transaction.
        tx: TransactionId,
        /// Client that submitted the row.
        expected: ClientId,
        /// Client that owns the transaction.
        actual: ClientId,
    },
    /// Transaction is already disputed.
    AlreadyDisputed(TransactionId),
    /// Transaction is not disputed.
    NotDisputed(TransactionId),
    /// Arithmetic overflow.
    ArithmeticOverflow,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate => f.write_str("duplicate"),
            Self::Locked => f.write_str("locked"),
            Self::InsufficientFunds => f.write_str("insufficient_funds"),
            Self::UnknownTx => f.write_str("unknown_tx"),
            Self::UnknownAccount(client) => write!(f, "unknown_client: {client}"),
            Self::InvalidAmount => f.write_str("invalid_amount"),
            Self::TransactionNotOwned {
                tx,
                expected,
                actual,
            } => write!(
                f,
                "wrong_client: transaction {tx} belongs to client {actual}, not {expected}"
            ),
            Self::AlreadyDisputed(tx) => write!(f, "already_disputed: transaction {tx}"),
            Self::NotDisputed(tx) => write!(f, "not_disputed: transaction {tx}"),
            Self::ArithmeticOverflow => f.write_str("arithmetic_overflow"),
        }
    }
}

/// In-memory state for all clients.
#[derive(Debug, Default)]
pub struct Balances {
    accounts: BTreeMap<ClientId, Account>,
    history: HashMap<TransactionId, HistoryEntry>,
    seen: HashSet<TransactionId>,
}

impl Balances {
    /// Creates an empty balance store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies one validated transaction.
    ///
    /// Returns [`Outcome::Ignored`] with a [`Reason`] when a precondition is
    /// unmet or arithmetic overflows; balances stay unchanged.
    pub fn apply(&mut self, transaction: &Transaction) -> Outcome {
        match transaction.kind {
            TransactionKind::Deposit | TransactionKind::Withdrawal => {
                if self.seen.contains(&transaction.tx_id) {
                    return Outcome::Ignored(Reason::Duplicate);
                }
            }
            TransactionKind::Dispute | TransactionKind::Resolve | TransactionKind::Chargeback => {
                let entry = match self.history.get(&transaction.tx_id) {
                    Some(entry) => entry,
                    None => return Outcome::Ignored(Reason::UnknownTx),
                };

                if entry.client != transaction.client {
                    return Outcome::Ignored(Reason::TransactionNotOwned {
                        tx: transaction.tx_id,
                        expected: transaction.client,
                        actual: entry.client,
                    });
                }
            }
        }

        let locked = match self.accounts.get(&transaction.client) {
            Some(account) => account.locked,
            None => false,
        };

        if locked {
            return Outcome::Ignored(Reason::Locked);
        }

        match transaction.kind {
            TransactionKind::Deposit => self.apply_deposit(transaction),
            TransactionKind::Withdrawal => self.apply_withdrawal(transaction),
            TransactionKind::Dispute => self.apply_dispute(transaction),
            TransactionKind::Resolve => self.apply_resolve(transaction),
            TransactionKind::Chargeback => self.apply_chargeback(transaction),
        }
    }

    /// Iterates accounts in client order.
    pub fn accounts(&self) -> impl Iterator<Item = (ClientId, &Account)> + '_ {
        self.accounts
            .iter()
            .map(|(client, account)| (*client, account))
    }

    fn apply_deposit(&mut self, transaction: &Transaction) -> Outcome {
        let amount = match transaction_amount(transaction) {
            Some(amount) => amount,
            None => return Outcome::Ignored(Reason::InvalidAmount),
        };

        let account = self.accounts.entry(transaction.client).or_default();
        let total = match account.total.checked_add(amount) {
            Some(total) => total,
            None => return Outcome::Ignored(Reason::ArithmeticOverflow),
        };

        account.total = total;
        self.record(transaction, LedgerKind::Deposit, amount);
        Outcome::Applied
    }

    fn apply_withdrawal(&mut self, transaction: &Transaction) -> Outcome {
        let amount = match transaction_amount(transaction) {
            Some(amount) => amount,
            None => return Outcome::Ignored(Reason::InvalidAmount),
        };

        let account = match self.accounts.get_mut(&transaction.client) {
            Some(account) => account,
            None => return Outcome::Ignored(Reason::UnknownAccount(transaction.client)),
        };

        // `available >= amount` collapses into one subtraction: the remainder
        // must still cover the held funds. Underflow means the amount
        // exceeded every fund the account has.
        let total = match account.total.checked_sub(amount) {
            Some(total) => total,
            None => return Outcome::Ignored(Reason::InsufficientFunds),
        };

        if total < account.held {
            return Outcome::Ignored(Reason::InsufficientFunds);
        }

        account.total = total;
        self.record(transaction, LedgerKind::Withdrawal, amount);
        Outcome::Applied
    }

    fn apply_dispute(&mut self, transaction: &Transaction) -> Outcome {
        let entry = match self.history.get_mut(&transaction.tx_id) {
            Some(entry) => entry,
            None => return Outcome::Ignored(Reason::UnknownTx),
        };

        if entry.disputed {
            return Outcome::Ignored(Reason::AlreadyDisputed(transaction.tx_id));
        }

        let amount = entry.amount;
        // defensive: the entry exists, so its account must too
        let account = match self.accounts.get_mut(&transaction.client) {
            Some(account) => account,
            None => return Outcome::Ignored(Reason::UnknownTx),
        };

        let available = match account.total.checked_sub(account.held) {
            // defensive: the invariant total >= held was violated
            None => return Outcome::Ignored(Reason::ArithmeticOverflow),
            Some(available) => available,
        };

        if available < amount {
            return Outcome::Ignored(Reason::InsufficientFunds);
        }

        let held = match account.held.checked_add(amount) {
            Some(held) => held,
            None => return Outcome::Ignored(Reason::ArithmeticOverflow),
        };

        account.held = held;
        entry.disputed = true;
        Outcome::Applied
    }

    fn apply_resolve(&mut self, transaction: &Transaction) -> Outcome {
        let entry = match self.history.get_mut(&transaction.tx_id) {
            Some(entry) => entry,
            None => return Outcome::Ignored(Reason::UnknownTx),
        };

        if !entry.disputed {
            return Outcome::Ignored(Reason::NotDisputed(transaction.tx_id));
        }

        let amount = entry.amount;
        // defensive: the entry exists, so its account must too
        let account = match self.accounts.get_mut(&transaction.client) {
            Some(account) => account,
            None => return Outcome::Ignored(Reason::UnknownTx),
        };

        // invariant: held >= amount for any disputed entry.
        let held = match account.held.checked_sub(amount) {
            // defensive: the invariant held >= amount was violated
            None => return Outcome::Ignored(Reason::ArithmeticOverflow),
            Some(held) => held,
        };

        account.held = held;
        entry.disputed = false;
        Outcome::Applied
    }

    fn apply_chargeback(&mut self, transaction: &Transaction) -> Outcome {
        let entry = match self.history.get(&transaction.tx_id) {
            Some(entry) => entry,
            None => return Outcome::Ignored(Reason::UnknownTx),
        };

        if !entry.disputed {
            return Outcome::Ignored(Reason::NotDisputed(transaction.tx_id));
        }

        let amount = entry.amount;
        let kind = entry.kind;
        // defensive: the entry exists, so its account must too
        let account = match self.accounts.get_mut(&transaction.client) {
            Some(account) => account,
            None => return Outcome::Ignored(Reason::UnknownTx),
        };

        let total = match kind {
            LedgerKind::Deposit => account.total.checked_sub(amount),
            LedgerKind::Withdrawal => account.total.checked_add(amount),
        };

        let total = match total {
            // defensive: overflow cannot happen for validated state
            None => return Outcome::Ignored(Reason::ArithmeticOverflow),
            Some(total) => total,
        };

        // invariant: held >= amount for any disputed entry.
        let held = match account.held.checked_sub(amount) {
            // defensive: the invariant held >= amount was violated
            None => return Outcome::Ignored(Reason::ArithmeticOverflow),
            Some(held) => held,
        };

        account.total = total;
        account.held = held;
        account.locked = true;
        // The entry leaves history so the tx can never be disputed again;
        // `seen` keeps the ID reserved forever.
        self.history.remove(&transaction.tx_id);
        Outcome::Applied
    }

    fn record(&mut self, transaction: &Transaction, kind: LedgerKind, amount: Amount) {
        self.history.insert(
            transaction.tx_id,
            HistoryEntry {
                client: transaction.client,
                kind,
                amount,
                disputed: false,
            },
        );
        self.seen.insert(transaction.tx_id);
    }
}

fn transaction_amount(transaction: &Transaction) -> Option<Amount> {
    match transaction.amount {
        Some(amount) if amount > 0 => Some(amount),
        Some(_) => None,
        None => None,
    }
}

#[cfg(test)]
impl Balances {
    /// Inserts an account for tests.
    pub(crate) fn insert_account_for_test(&mut self, client: ClientId, account: Account) {
        self.accounts.insert(client, account);
    }

    /// Returns whether `tx_id` has been consumed.
    pub(crate) fn is_consumed(&self, tx_id: TransactionId) -> bool {
        self.seen.contains(&tx_id)
    }
}

#[cfg(test)]
mod tests;
