//! In-memory account balances and transaction history.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use crate::models::{Account, Amount, ClientId, HistoryEntry, Transaction, TransactionId};

/// Why a validated transaction could not be applied.
#[derive(Debug)]
#[non_exhaustive]
pub enum ApplyError {
    /// Transaction ID was already consumed.
    DuplicateTransaction(TransactionId),
    /// Account is locked.
    AccountLocked(ClientId),
    /// Withdrawal referenced an unknown account.
    UnknownAccount(ClientId),
    /// Dispute-class row referenced an unknown transaction.
    UnknownTransaction(TransactionId),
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
    /// Available funds are insufficient.
    InsufficientAvailableFunds {
        /// Available funds.
        available: Amount,
        /// Required amount.
        amount: Amount,
    },
    /// Arithmetic overflow.
    ArithmeticOverflow,
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateTransaction(tx) => {
                write!(f, "duplicate: transaction {tx} already consumed")
            }
            Self::AccountLocked(client) => write!(f, "locked: client {client}"),
            Self::UnknownAccount(client) => write!(f, "unknown_client: {client}"),
            Self::UnknownTransaction(tx) => write!(f, "unknown_tx: {tx}"),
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
            Self::InsufficientAvailableFunds { available, amount } => write!(
                f,
                "insufficient_funds: available {available}, amount {amount}"
            ),
            Self::ArithmeticOverflow => f.write_str("arithmetic_overflow"),
        }
    }
}

impl std::error::Error for ApplyError {}

/// Whether a valid transaction changed the balances.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Transaction was applied.
    Applied,
    /// Transaction was ignored.
    Ignored(Reason),
}

/// Why a valid transaction was ignored.
#[derive(Debug, PartialEq, Eq)]
pub enum Reason {
    /// Transaction ID was already used.
    Duplicate,
    /// Account is locked.
    Locked,
    /// Withdrawal exceeds available funds.
    InsufficientFunds,
    /// Referenced transaction was never processed.
    UnknownTx,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate => f.write_str("duplicate"),
            Self::Locked => f.write_str("locked"),
            Self::InsufficientFunds => f.write_str("insufficient_funds"),
            Self::UnknownTx => f.write_str("unknown_tx"),
        }
    }
}

/// In-memory state for all clients.
#[derive(Debug, Default)]
pub struct Balances {
    accounts: BTreeMap<ClientId, Account>,
    // Used once apply is implemented.
    #[allow(dead_code)]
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
    /// # Errors
    ///
    /// Returns [`ApplyError`] if a precondition fails or arithmetic overflows.
    pub fn apply(&mut self, _transaction: &Transaction) -> Result<Outcome, ApplyError> {
        // TODO: apply transaction types.
        Ok(Outcome::Applied)
    }

    /// Iterates accounts in client order.
    pub fn accounts(&self) -> impl Iterator<Item = (ClientId, &Account)> + '_ {
        self.accounts
            .iter()
            .map(|(client, account)| (*client, account))
    }

    /// Returns whether `tx_id` has been consumed.
    pub fn is_consumed(&self, tx_id: TransactionId) -> bool {
        self.seen.contains(&tx_id)
    }
}

#[cfg(test)]
impl Balances {
    /// Inserts an account for tests.
    pub(crate) fn insert_account_for_test(&mut self, client: ClientId, account: Account) {
        self.accounts.insert(client, account);
    }
}

#[cfg(test)]
mod tests;
