use super::*;
use crate::models::{Account, Amount, ClientId, HistoryEntry, LedgerKind};

fn account(total: Amount, held: Amount, locked: bool) -> Account {
    Account {
        total,
        held,
        locked,
    }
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
fn apply_error_display_names_the_failure() {
    assert_eq!(
        ApplyError::DuplicateTransaction(9).to_string(),
        "duplicate: transaction 9 already consumed"
    );
    assert_eq!(ApplyError::AccountLocked(7).to_string(), "locked: client 7");
}
