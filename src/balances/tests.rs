use super::*;
use crate::models::{
    Account, Amount, ClientId, HistoryEntry, LedgerKind, Transaction, TransactionId,
    TransactionKind,
};

fn account(total: Amount, held: Amount, locked: bool) -> Account {
    Account {
        total,
        held,
        locked,
    }
}

fn transaction(
    kind: TransactionKind,
    client: ClientId,
    tx_id: TransactionId,
    amount: Option<Amount>,
) -> Transaction {
    Transaction {
        kind,
        client,
        tx_id,
        amount,
    }
}

fn deposit(client: ClientId, tx_id: TransactionId, amount: Amount) -> Transaction {
    transaction(TransactionKind::Deposit, client, tx_id, Some(amount))
}

fn withdrawal(client: ClientId, tx_id: TransactionId, amount: Amount) -> Transaction {
    transaction(TransactionKind::Withdrawal, client, tx_id, Some(amount))
}

fn dispute(client: ClientId, tx_id: TransactionId) -> Transaction {
    transaction(TransactionKind::Dispute, client, tx_id, None)
}

fn resolve(client: ClientId, tx_id: TransactionId) -> Transaction {
    transaction(TransactionKind::Resolve, client, tx_id, None)
}

fn chargeback(client: ClientId, tx_id: TransactionId) -> Transaction {
    transaction(TransactionKind::Chargeback, client, tx_id, None)
}

#[test]
fn new_balances_are_empty() {
    let balances = Balances::new();

    assert!(balances.accounts.is_empty());
    assert!(balances.history.is_empty());
    assert!(balances.seen.is_empty());
    assert_eq!(balances.accounts().count(), 0);
    assert!(!balances.is_consumed(1));
}

#[test]
fn accounts_iterate_in_client_order() {
    let mut balances = Balances::new();
    balances.accounts.insert(3, account(30_000, 0, false));
    balances.accounts.insert(1, account(10_000, 0, false));
    balances.accounts.insert(2, account(20_000, 0, false));

    let clients: Vec<ClientId> = balances.accounts().map(|(client, _)| client).collect();

    assert_eq!(clients, vec![1, 2, 3]);
}

#[test]
fn history_is_kept_separately_from_accounts() {
    let mut balances = Balances::new();
    balances.history.insert(
        9,
        HistoryEntry {
            client: 1,
            kind: LedgerKind::Deposit,
            amount: 15_000,
            disputed: false,
        },
    );

    assert_eq!(balances.history.len(), 1);
    assert_eq!(balances.accounts().count(), 0);
}

#[test]
fn consumed_ids_are_tracked() {
    let mut balances = Balances::new();
    assert!(!balances.is_consumed(1));

    balances.seen.insert(1);

    assert!(balances.is_consumed(1));
    assert!(!balances.is_consumed(2));
}

#[test]
fn reason_display_uses_the_spec_tags() {
    assert_eq!(Reason::Duplicate.to_string(), "duplicate");
    assert_eq!(Reason::Locked.to_string(), "locked");
    assert_eq!(Reason::InsufficientFunds.to_string(), "insufficient_funds");
    assert_eq!(Reason::UnknownTx.to_string(), "unknown_tx");
}

#[test]
fn reason_display_covers_all_failure_reasons() {
    assert_eq!(Reason::UnknownAccount(3).to_string(), "unknown_client: 3");
    assert_eq!(Reason::InvalidAmount.to_string(), "invalid_amount");
    assert_eq!(
        Reason::TransactionNotOwned {
            tx: 1,
            expected: 2,
            actual: 3,
        }
        .to_string(),
        "wrong_client: transaction 1 belongs to client 3, not 2"
    );
    assert_eq!(
        Reason::AlreadyDisputed(5).to_string(),
        "already_disputed: transaction 5"
    );
    assert_eq!(
        Reason::NotDisputed(6).to_string(),
        "not_disputed: transaction 6"
    );
    assert_eq!(
        Reason::ArithmeticOverflow.to_string(),
        "arithmetic_overflow"
    );
}

#[test]
fn deposit_creates_account_and_records_history() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 10, 15_000)), Outcome::Applied);
    assert_eq!(balances.accounts.get(&1), Some(&account(15_000, 0, false)));
    assert_eq!(
        balances.history.get(&10),
        Some(&HistoryEntry {
            client: 1,
            kind: LedgerKind::Deposit,
            amount: 15_000,
            disputed: false,
        })
    );
    assert!(balances.is_consumed(10));
}

#[test]
fn deposit_accumulates_on_an_existing_account() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&deposit(1, 2, 2_500)), Outcome::Applied);

    assert_eq!(balances.accounts.get(&1), Some(&account(12_500, 0, false)));
}

#[test]
fn duplicate_deposit_is_ignored_globally_and_never_reclaims_the_id() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(
        balances.apply(&deposit(1, 1, 10_000)),
        Outcome::Ignored(Reason::Duplicate)
    );
    assert_eq!(
        balances.apply(&deposit(2, 1, 20_000)),
        Outcome::Ignored(Reason::Duplicate)
    );
    assert!(!balances.accounts.contains_key(&2));

    assert_eq!(balances.apply(&deposit(2, 2, 20_000)), Outcome::Applied);
    assert_eq!(balances.accounts.get(&2), Some(&account(20_000, 0, false)));
}

#[test]
fn duplicate_withdrawal_is_an_idempotent_no_op() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&withdrawal(1, 2, 5_000)), Outcome::Applied);
    assert_eq!(
        balances.apply(&withdrawal(1, 2, 5_000)),
        Outcome::Ignored(Reason::Duplicate)
    );
    assert_eq!(balances.accounts.get(&1), Some(&account(5_000, 0, false)));
}

#[test]
fn withdrawal_reduces_total_and_records_history() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 50_000)), Outcome::Applied);
    assert_eq!(balances.apply(&withdrawal(1, 2, 20_000)), Outcome::Applied);

    assert_eq!(balances.accounts.get(&1), Some(&account(30_000, 0, false)));
    assert_eq!(
        balances.history.get(&2),
        Some(&HistoryEntry {
            client: 1,
            kind: LedgerKind::Withdrawal,
            amount: 20_000,
            disputed: false,
        })
    );
}

#[test]
fn withdrawal_for_unknown_client_is_ignored_and_unclaimed() {
    let mut balances = Balances::new();

    assert_eq!(
        balances.apply(&withdrawal(1, 1, 10_000)),
        Outcome::Ignored(Reason::UnknownAccount(1))
    );
    assert!(!balances.accounts.contains_key(&1));
    assert!(!balances.is_consumed(1));
}

#[test]
fn insufficient_withdrawal_is_ignored_and_can_be_retried() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(
        balances.apply(&withdrawal(1, 2, 15_000)),
        Outcome::Ignored(Reason::InsufficientFunds)
    );
    assert_eq!(balances.accounts.get(&1), Some(&account(10_000, 0, false)));
    assert!(!balances.is_consumed(2));

    assert_eq!(balances.apply(&withdrawal(1, 3, 10_000)), Outcome::Applied);
    assert_eq!(balances.accounts.get(&1), Some(&account(0, 0, false)));
}

#[test]
fn withdrawal_cannot_spend_held_funds() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 20_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(
        balances.apply(&withdrawal(1, 2, 10_000)),
        Outcome::Ignored(Reason::InsufficientFunds)
    );
    assert_eq!(
        balances.accounts.get(&1),
        Some(&account(20_000, 20_000, false))
    );
}

#[test]
fn deposit_overflow_is_ignored_and_leaves_state_unchanged() {
    let mut balances = Balances::new();
    balances.accounts.insert(1, account(Amount::MAX, 0, false));

    assert_eq!(
        balances.apply(&deposit(1, 1, 1)),
        Outcome::Ignored(Reason::ArithmeticOverflow)
    );
    assert_eq!(
        balances.accounts.get(&1),
        Some(&account(Amount::MAX, 0, false))
    );
    assert!(!balances.is_consumed(1));
}

#[test]
fn monetary_transactions_require_a_positive_amount() {
    let mut balances = Balances::new();

    for amount in [None, Some(0)] {
        let row = transaction(TransactionKind::Deposit, 1, 1, amount);
        assert_eq!(
            balances.apply(&row),
            Outcome::Ignored(Reason::InvalidAmount),
            "deposit amount {amount:?} should be rejected"
        );
    }
    assert!(!balances.accounts.contains_key(&1));

    let row = transaction(TransactionKind::Withdrawal, 1, 1, Some(0));
    assert_eq!(
        balances.apply(&row),
        Outcome::Ignored(Reason::InvalidAmount)
    );
}

#[test]
fn dispute_holds_funds_and_marks_the_history_entry() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 30_000)), Outcome::Applied);
    assert_eq!(balances.apply(&deposit(1, 2, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);

    assert_eq!(
        balances.accounts.get(&1),
        Some(&account(40_000, 30_000, false))
    );
    assert_eq!(
        balances.history.get(&1).map(|entry| entry.disputed),
        Some(true)
    );
}

#[test]
fn dispute_twice_is_ignored() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(
        balances.apply(&dispute(1, 1)),
        Outcome::Ignored(Reason::AlreadyDisputed(1))
    );
    assert_eq!(
        balances.accounts.get(&1),
        Some(&account(10_000, 10_000, false))
    );
}

#[test]
fn dispute_of_unknown_transaction_is_ignored_and_unclaimed() {
    let mut balances = Balances::new();

    assert_eq!(
        balances.apply(&dispute(1, 1)),
        Outcome::Ignored(Reason::UnknownTx)
    );
    assert!(!balances.accounts.contains_key(&1));
    assert!(!balances.is_consumed(1));

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
}

#[test]
fn dispute_by_another_client_is_ignored() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(
        balances.apply(&dispute(2, 1)),
        Outcome::Ignored(Reason::TransactionNotOwned {
            tx: 1,
            expected: 2,
            actual: 1,
        })
    );
    assert!(!balances.accounts.contains_key(&2));
}

#[test]
fn dispute_requires_available_funds() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&withdrawal(1, 2, 10_000)), Outcome::Applied);
    assert_eq!(
        balances.apply(&dispute(1, 2)),
        Outcome::Ignored(Reason::InsufficientFunds)
    );
    assert_eq!(balances.accounts.get(&1), Some(&account(0, 0, false)));
    assert_eq!(
        balances.history.get(&2).map(|entry| entry.disputed),
        Some(false)
    );
}

#[test]
fn resolve_releases_held_funds_and_allows_another_dispute() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 20_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(balances.apply(&resolve(1, 1)), Outcome::Applied);

    assert_eq!(balances.accounts.get(&1), Some(&account(20_000, 0, false)));
    assert_eq!(
        balances.history.get(&1).map(|entry| entry.disputed),
        Some(false)
    );
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(
        balances.accounts.get(&1),
        Some(&account(20_000, 20_000, false))
    );
}

#[test]
fn resolve_without_dispute_is_ignored() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(
        balances.apply(&resolve(1, 1)),
        Outcome::Ignored(Reason::NotDisputed(1))
    );
    assert_eq!(balances.accounts.get(&1), Some(&account(10_000, 0, false)));
}

#[test]
fn resolve_twice_is_ignored() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(balances.apply(&resolve(1, 1)), Outcome::Applied);
    assert_eq!(
        balances.apply(&resolve(1, 1)),
        Outcome::Ignored(Reason::NotDisputed(1))
    );
}

#[test]
fn chargeback_of_deposit_reduces_total_and_locks() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 25_000)), Outcome::Applied);
    assert_eq!(balances.apply(&deposit(1, 2, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(balances.apply(&chargeback(1, 1)), Outcome::Applied);

    assert_eq!(balances.accounts.get(&1), Some(&account(10_000, 0, true)));
    assert!(!balances.history.contains_key(&1));
    assert!(balances.is_consumed(1));
}

#[test]
fn chargeback_of_withdrawal_returns_funds_and_locks() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 50_000)), Outcome::Applied);
    assert_eq!(balances.apply(&withdrawal(1, 2, 20_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 2)), Outcome::Applied);
    assert_eq!(balances.apply(&chargeback(1, 2)), Outcome::Applied);

    assert_eq!(balances.accounts.get(&1), Some(&account(50_000, 0, true)));
    assert!(!balances.history.contains_key(&2));
    assert!(balances.is_consumed(2));
}

#[test]
fn chargeback_without_dispute_is_ignored_and_does_not_lock() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(
        balances.apply(&chargeback(1, 1)),
        Outcome::Ignored(Reason::NotDisputed(1))
    );
    assert_eq!(balances.accounts.get(&1), Some(&account(10_000, 0, false)));
    assert!(balances.history.contains_key(&1));
}

#[test]
fn chargeback_of_unknown_transaction_is_ignored() {
    let mut balances = Balances::new();

    assert_eq!(
        balances.apply(&chargeback(1, 1)),
        Outcome::Ignored(Reason::UnknownTx)
    );
    assert!(!balances.accounts.contains_key(&1));
}

#[test]
fn chargeback_does_not_free_the_transaction_id() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 20_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(balances.apply(&chargeback(1, 1)), Outcome::Applied);

    assert_eq!(
        balances.apply(&deposit(2, 1, 30_000)),
        Outcome::Ignored(Reason::Duplicate)
    );
    assert!(!balances.accounts.contains_key(&2));
    assert!(balances.is_consumed(1));
}

#[test]
fn locked_account_ignores_every_transaction_kind() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&deposit(1, 2, 5_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(balances.apply(&chargeback(1, 1)), Outcome::Applied);
    assert_eq!(balances.accounts.get(&1), Some(&account(5_000, 0, true)));

    // tx 2 stays in history, so dispute-class rows for it reach the locked
    // check; deposits and withdrawals always do.
    for row in [
        deposit(1, 3, 10_000),
        withdrawal(1, 4, 1_000),
        dispute(1, 2),
        resolve(1, 2),
        chargeback(1, 2),
    ] {
        assert_eq!(
            balances.apply(&row),
            Outcome::Ignored(Reason::Locked),
            "{:?} should be ignored for a locked account",
            row.kind
        );
    }
    assert_eq!(balances.accounts.get(&1), Some(&account(5_000, 0, true)));

    // The shared known-tx and ownership checks run before the locked check.
    assert_eq!(
        balances.apply(&dispute(1, 9)),
        Outcome::Ignored(Reason::UnknownTx)
    );
    assert_eq!(balances.apply(&deposit(2, 6, 1_000)), Outcome::Applied);
    assert_eq!(
        balances.apply(&dispute(1, 6)),
        Outcome::Ignored(Reason::TransactionNotOwned {
            tx: 6,
            expected: 1,
            actual: 2,
        })
    );

    assert_eq!(balances.apply(&deposit(2, 7, 10_000)), Outcome::Applied);
    assert_eq!(balances.accounts.get(&2), Some(&account(11_000, 0, false)));
}

#[test]
fn transaction_amount_accepts_only_positive_values() {
    assert_eq!(transaction_amount(&deposit(1, 1, 1)), Some(1));
    assert_eq!(transaction_amount(&deposit(1, 1, 0)), None);
    assert_eq!(
        transaction_amount(&transaction(TransactionKind::Deposit, 1, 1, None)),
        None
    );
}

#[test]
fn record_claims_the_id_and_stores_history() {
    let mut balances = Balances::new();
    let row = deposit(7, 42, 12_500);

    balances.record(&row, LedgerKind::Deposit, 12_500);

    assert!(balances.is_consumed(42));
    assert_eq!(
        balances.history.get(&42),
        Some(&HistoryEntry {
            client: 7,
            kind: LedgerKind::Deposit,
            amount: 12_500,
            disputed: false,
        })
    );
}

#[test]
fn duplicate_check_precedes_the_locked_check_for_monetary_rows() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    balances
        .accounts
        .get_mut(&1)
        .expect("account should exist")
        .locked = true;

    assert_eq!(
        balances.apply(&deposit(1, 1, 10_000)),
        Outcome::Ignored(Reason::Duplicate)
    );
}

#[test]
fn dispute_without_an_account_falls_back_to_unknown_tx() {
    let mut balances = Balances::new();
    balances.history.insert(
        1,
        HistoryEntry {
            client: 1,
            kind: LedgerKind::Deposit,
            amount: 10_000,
            disputed: false,
        },
    );

    assert_eq!(
        balances.apply(&dispute(1, 1)),
        Outcome::Ignored(Reason::UnknownTx)
    );
}

#[test]
fn resolve_of_unknown_transaction_is_ignored() {
    let mut balances = Balances::new();

    assert_eq!(
        balances.apply(&resolve(1, 1)),
        Outcome::Ignored(Reason::UnknownTx)
    );
    assert!(!balances.is_consumed(1));
}

#[test]
fn resolve_without_an_account_falls_back_to_unknown_tx() {
    let mut balances = Balances::new();
    balances.history.insert(
        1,
        HistoryEntry {
            client: 1,
            kind: LedgerKind::Deposit,
            amount: 10_000,
            disputed: true,
        },
    );

    assert_eq!(
        balances.apply(&resolve(1, 1)),
        Outcome::Ignored(Reason::UnknownTx)
    );
}

#[test]
fn resolve_underflow_is_defensively_ignored() {
    let mut balances = Balances::new();
    balances.history.insert(
        1,
        HistoryEntry {
            client: 1,
            kind: LedgerKind::Deposit,
            amount: 1,
            disputed: true,
        },
    );
    // Invalid state: held must be >= the disputed amount.
    balances.accounts.insert(1, account(0, 0, false));

    assert_eq!(
        balances.apply(&resolve(1, 1)),
        Outcome::Ignored(Reason::ArithmeticOverflow)
    );
    assert_eq!(balances.accounts.get(&1), Some(&account(0, 0, false)));
    assert_eq!(
        balances.history.get(&1).map(|entry| entry.disputed),
        Some(true)
    );
}

#[test]
fn resolve_and_chargeback_ignore_another_clients_transaction() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);

    let expected = Outcome::Ignored(Reason::TransactionNotOwned {
        tx: 1,
        expected: 2,
        actual: 1,
    });
    assert_eq!(balances.apply(&resolve(2, 1)), expected);
    assert_eq!(balances.apply(&chargeback(2, 1)), expected);
    assert_eq!(
        balances.accounts.get(&1),
        Some(&account(10_000, 10_000, false))
    );
    assert_eq!(
        balances.history.get(&1).map(|entry| entry.disputed),
        Some(true)
    );
}

#[test]
fn chargeback_after_resolve_is_not_disputed() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(balances.apply(&resolve(1, 1)), Outcome::Applied);
    assert_eq!(
        balances.apply(&chargeback(1, 1)),
        Outcome::Ignored(Reason::NotDisputed(1))
    );
    assert_eq!(balances.accounts.get(&1), Some(&account(10_000, 0, false)));
}

#[test]
fn resolve_after_a_chargeback_of_the_same_tx_reports_unknown_tx() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);
    assert_eq!(balances.apply(&chargeback(1, 1)), Outcome::Applied);

    // The chargeback removed the tx from history, so the resolve reports
    // unknown_tx rather than locked or not_disputed.
    assert_eq!(
        balances.apply(&resolve(1, 1)),
        Outcome::Ignored(Reason::UnknownTx)
    );
    assert_eq!(balances.accounts.get(&1), Some(&account(0, 0, true)));
}

#[test]
fn chargeback_without_an_account_falls_back_to_unknown_tx() {
    let mut balances = Balances::new();
    balances.history.insert(
        1,
        HistoryEntry {
            client: 1,
            kind: LedgerKind::Deposit,
            amount: 10_000,
            disputed: true,
        },
    );

    assert_eq!(
        balances.apply(&chargeback(1, 1)),
        Outcome::Ignored(Reason::UnknownTx)
    );
}

#[test]
fn chargeback_underflow_is_defensively_ignored() {
    let mut balances = Balances::new();
    balances.history.insert(
        1,
        HistoryEntry {
            client: 1,
            kind: LedgerKind::Deposit,
            amount: 1,
            disputed: true,
        },
    );
    // Invalid state: held must be >= the disputed amount.
    balances.accounts.insert(1, account(1, 0, false));

    assert_eq!(
        balances.apply(&chargeback(1, 1)),
        Outcome::Ignored(Reason::ArithmeticOverflow)
    );
    assert_eq!(balances.accounts.get(&1), Some(&account(1, 0, false)));
    assert!(balances.history.contains_key(&1));
    assert!(!balances.is_consumed(1));
}

#[test]
fn chargeback_of_a_withdrawal_rejects_total_overflow() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&withdrawal(1, 2, 5_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 2)), Outcome::Applied);
    balances
        .accounts
        .insert(1, account(Amount::MAX, 5_000, false));

    assert_eq!(
        balances.apply(&chargeback(1, 2)),
        Outcome::Ignored(Reason::ArithmeticOverflow)
    );
    assert_eq!(
        balances.accounts.get(&1),
        Some(&account(Amount::MAX, 5_000, false))
    );
    assert!(balances.history.contains_key(&2));
}

#[test]
fn clients_are_isolated_from_each_other() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 30_000)), Outcome::Applied);
    assert_eq!(balances.apply(&deposit(2, 2, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&withdrawal(2, 3, 4_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(1, 1)), Outcome::Applied);

    assert_eq!(
        balances.accounts.get(&1),
        Some(&account(30_000, 30_000, false))
    );
    assert_eq!(balances.accounts.get(&2), Some(&account(6_000, 0, false)));
    assert!(!balances.accounts.contains_key(&3));

    // A failed interaction with client 1 does not touch client 2.
    assert_eq!(
        balances.apply(&dispute(2, 1)),
        Outcome::Ignored(Reason::TransactionNotOwned {
            tx: 1,
            expected: 2,
            actual: 1,
        })
    );
    assert_eq!(balances.accounts.get(&2), Some(&account(6_000, 0, false)));
}

#[test]
fn interleaved_client_activity_keeps_per_client_state() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 20_000)), Outcome::Applied);
    assert_eq!(balances.apply(&deposit(2, 2, 50_000)), Outcome::Applied);
    assert_eq!(balances.apply(&deposit(3, 3, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&withdrawal(1, 4, 5_000)), Outcome::Applied);
    assert_eq!(balances.apply(&dispute(2, 2)), Outcome::Applied);
    assert_eq!(balances.apply(&chargeback(2, 2)), Outcome::Applied);
    assert_eq!(
        balances.apply(&deposit(2, 5, 8_000)),
        Outcome::Ignored(Reason::Locked)
    );
    assert_eq!(balances.apply(&withdrawal(3, 6, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&deposit(3, 7, 2_500)), Outcome::Applied);

    assert_eq!(balances.accounts.get(&1), Some(&account(15_000, 0, false)));
    assert_eq!(balances.accounts.get(&2), Some(&account(0, 0, true)));
    assert_eq!(balances.accounts.get(&3), Some(&account(2_500, 0, false)));
}

#[test]
fn withdrawal_of_the_exact_available_succeeds() {
    let mut balances = Balances::new();

    assert_eq!(balances.apply(&deposit(1, 1, 10_000)), Outcome::Applied);
    assert_eq!(balances.apply(&withdrawal(1, 2, 10_000)), Outcome::Applied);

    assert_eq!(balances.accounts.get(&1), Some(&account(0, 0, false)));
}
