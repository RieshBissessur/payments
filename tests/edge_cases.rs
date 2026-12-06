//! Edge-case integration tests: malformed rows, skipped transactions, and
//! multi-customer lifecycles through the public pipeline.
//!
//! Every test asserts both the balances CSV (stdout) and the skip log
//! (stderr), because a skipped row changes what later rows may do.

use std::io::Cursor;

use payments::balances::Balances;
use payments::csv::{stream_transactions, write_balances};

/// Runs `input` through the pipeline, returning `(balances_csv, skip_log)`.
fn run(input: &str) -> (String, String) {
    let mut balances = Balances::new();
    let mut log = Vec::new();
    stream_transactions(Cursor::new(input.as_bytes()), &mut balances, &mut log)
        .expect("streaming should not fail");

    let mut out = Vec::new();
    write_balances(&balances, &mut out).expect("balances should write");

    (
        String::from_utf8(out).expect("balances should be UTF-8"),
        String::from_utf8(log).expect("log should be UTF-8"),
    )
}

#[test]
fn a_skipped_deposit_leaves_nothing_to_withdraw() {
    let input = "\
type,client,tx,amount
deposit,1,1,abc
withdrawal,1,2,1.0
deposit,1,3,2.0
withdrawal,1,4,1.0
";
    let (output, log) = run(input);

    // The malformed deposit is skipped, so the first withdrawal has no
    // account to draw from; the later valid deposit funds the last one.
    assert_eq!(
        log,
        "row 2: invalid_amount_not_numeric: abc\nrow 3: unknown_client: 1\n"
    );
    assert_eq!(
        output,
        "client,available,held,total,locked\n1,1,0,1,false\n"
    );
}

#[test]
fn a_skipped_deposit_cannot_be_disputed_or_charged_back() {
    let input = "\
type,client,tx,amount
deposit,1,1,
dispute,1,1
resolve,1,1
chargeback,1,1
";
    let (output, log) = run(input);

    // The deposit never entered history, so the dispute-class rows are
    // unknown_tx and the account is never created or locked.
    assert_eq!(
        log,
        "row 2: invalid_amount_not_numeric: \n\
         row 3: unknown_tx\n\
         row 4: unknown_tx\n\
         row 5: unknown_tx\n"
    );
    assert_eq!(output, "client,available,held,total,locked\n");
}

#[test]
fn a_skipped_dispute_never_locks_the_account() {
    let input = "\
type,client,tx,amount
deposit,1,1,5.0
dispute,x,1
resolve,1,1
chargeback,1,1
withdrawal,1,2,3.0
";
    let (output, log) = run(input);

    // The malformed dispute row is skipped, so resolve and chargeback find
    // nothing disputed; the account stays unlocked and spendable.
    assert_eq!(
        log,
        "row 3: invalid_ids_not_numeric: client=x\n\
         row 4: not_disputed: transaction 1\n\
         row 5: not_disputed: transaction 1\n"
    );
    assert_eq!(
        output,
        "client,available,held,total,locked\n1,2,0,2,false\n"
    );
}

#[test]
fn oversized_withdrawals_never_drive_balances_negative() {
    let input = "\
type,client,tx,amount
deposit,1,1,1.0
withdrawal,1,2,2.0
withdrawal,1,3,1.0
withdrawal,1,4,0.0001
";
    let (output, log) = run(input);

    // Withdrawals beyond available funds are skipped; the account can
    // reach zero but never below it.
    assert_eq!(
        log,
        "row 3: insufficient_funds\nrow 5: insufficient_funds\n"
    );
    assert_eq!(
        output,
        "client,available,held,total,locked\n1,0,0,0,false\n"
    );
}

#[test]
fn multiple_customers_lifecycle_end_to_end() {
    let input = "\
type,client,tx,amount
deposit,1,1,10.0
deposit,2,2,20.0
deposit,3,3,5.0
withdrawal,1,4,2.5
dispute,2,2
chargeback,2,2
dispute,3,3
resolve,3,3
withdrawal,3,5,6.0
deposit,2,6,1.0
withdrawal,3,7,2.0
";
    let (output, log) = run(input);

    // Client 1 deposits and withdraws; client 2 is locked by a chargeback
    // and ignores everything after; client 3 disputes, resolves, then
    // withdraws within its available funds.
    assert_eq!(log, "row 10: insufficient_funds\nrow 11: locked\n");
    assert_eq!(
        output,
        "client,available,held,total,locked\n\
         1,7.5,0,7.5,false\n\
         2,0,0,0,true\n\
         3,3,0,3,false\n"
    );
}

#[test]
fn malformed_rows_for_one_client_leave_others_untouched() {
    let input = "\
type,client,tx,amount
deposit,1,1,abc
deposit,2,2,10.0
dispute,2,3
chargeback,1,2
withdrawal,1,4,1.0
";
    let (output, log) = run(input);

    // Client 1's malformed deposit never creates an account, its
    // chargeback targets another client's transaction, and none of it
    // affects client 2's balance.
    assert_eq!(
        log,
        "row 2: invalid_amount_not_numeric: abc\n\
         row 4: unknown_tx\n\
         row 5: wrong_client: transaction 2 belongs to client 2, not 1\n\
         row 6: unknown_client: 1\n"
    );
    assert_eq!(
        output,
        "client,available,held,total,locked\n2,10,0,10,false\n"
    );
}
