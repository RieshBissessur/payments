use std::io::Cursor;

use super::*;
use crate::balances::Balances;
use crate::models::{Account, Amount, BalanceRow, TransactionKind};

fn cells(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

fn parse_error(values: &[&str]) -> ParseError {
    deserialize_transaction(&cells(values)).expect_err("row should be rejected")
}

fn amount(value: &str) -> Amount {
    deserialize_transaction(&cells(&["deposit", "1", "1", value]))
        .expect("deposit row should be valid")
        .amount
        .expect("deposit must carry an amount")
}

fn process_log(input: &str) -> String {
    let mut balances = Balances::new();
    let mut log = Vec::new();
    stream_transactions(Cursor::new(input.as_bytes()), &mut balances, &mut log)
        .expect("streaming should not fail");
    String::from_utf8(log).expect("log should be UTF-8")
}

fn account(total: Amount, held: Amount, locked: bool) -> Account {
    Account {
        total,
        held,
        locked,
    }
}

#[test]
fn deserialize_deposit_parses_fields_and_scales_amount() {
    let tx =
        deserialize_transaction(&cells(&["deposit", "1", "42", "1.5"])).expect("valid deposit");

    assert_eq!(tx.kind, TransactionKind::Deposit);
    assert_eq!(tx.client, 1);
    assert_eq!(tx.tx_id, 42);
    assert_eq!(tx.amount, Some(15_000));
}

#[test]
fn deserialize_withdrawal_parses_fields_and_scales_amount() {
    let tx = deserialize_transaction(&cells(&["withdrawal", "2", "7", "0.25"]))
        .expect("valid withdrawal");

    assert_eq!(tx.kind, TransactionKind::Withdrawal);
    assert_eq!(tx.client, 2);
    assert_eq!(tx.tx_id, 7);
    assert_eq!(tx.amount, Some(2_500));
}

#[test]
fn deserialize_trims_whitespace_around_fields() {
    let tx = deserialize_transaction(&cells(&[" deposit ", " 1 ", " 42 ", " 1.5000 "]))
        .expect("valid padded deposit");

    assert_eq!(tx.kind, TransactionKind::Deposit);
    assert_eq!(tx.client, 1);
    assert_eq!(tx.tx_id, 42);
    assert_eq!(tx.amount, Some(15_000));
}

#[test]
fn deserialize_dispute_accepts_three_fields() {
    let tx = deserialize_transaction(&cells(&["dispute", "7", "9"])).expect("valid dispute");

    assert_eq!(tx.kind, TransactionKind::Dispute);
    assert_eq!(tx.amount, None);
}

#[test]
fn deserialize_dispute_ignores_fourth_field() {
    let tx = deserialize_transaction(&cells(&["dispute", "7", "9", "not-a-number"]))
        .expect("dispute amount is ignored");

    assert_eq!(tx.amount, None);
}

#[test]
fn deserialize_resolve_and_chargeback_need_no_amount() {
    for kind in ["resolve", "chargeback"] {
        let tx = deserialize_transaction(&cells(&[kind, "1", "2"]))
            .expect("dispute-class row should be valid");

        assert_eq!(tx.amount, None);
    }
}

#[test]
fn deserialize_scales_decimal_amounts_exactly() {
    assert_eq!(amount("1"), 10_000);
    assert_eq!(amount("1.5"), 15_000);
    assert_eq!(amount("0.1234"), 1_234);
    assert_eq!(amount("0.0001"), 1);
    assert_eq!(amount("1.5000"), 15_000);
    assert_eq!(amount("+1.25"), 12_500);
    assert_eq!(amount(".5"), 5_000);
    assert_eq!(amount("1."), 10_000);
}

#[test]
fn deserialize_rejects_too_few_fields() {
    assert!(matches!(
        parse_error(&["deposit", "1"]),
        ParseError::InvalidFieldCount { count: 2 }
    ));
}

#[test]
fn deserialize_rejects_too_many_fields() {
    assert!(matches!(
        parse_error(&["deposit", "1", "2", "3.0", "extra"]),
        ParseError::InvalidFieldCount { count: 5 }
    ));
}

#[test]
fn deserialize_rejects_monetary_row_with_three_fields() {
    assert!(matches!(
        parse_error(&["withdrawal", "1", "2"]),
        ParseError::InvalidFieldCount { count: 3 }
    ));
}

#[test]
fn deserialize_rejects_unknown_transaction_type() {
    let err = parse_error(&["transfer", "1", "2", "1.0"]);

    assert!(matches!(err, ParseError::UnknownTransactionType(value) if value == "transfer"));
}

#[test]
fn deserialize_rejects_non_numeric_client() {
    let err = parse_error(&["deposit", "x", "1", "1.0"]);

    assert!(matches!(err, ParseError::InvalidClientId(value) if value == "x"));
}

#[test]
fn deserialize_rejects_client_overflow() {
    let err = parse_error(&["deposit", "70000", "1", "1.0"]);

    assert!(matches!(err, ParseError::ClientIdOverflow(value) if value == "70000"));
}

#[test]
fn deserialize_accepts_client_at_u16_boundary() {
    let tx = deserialize_transaction(&cells(&["deposit", "65535", "1", "1.0"]))
        .expect("u16::MAX is valid");

    assert_eq!(tx.client, 65_535);
}

#[test]
fn deserialize_rejects_non_numeric_transaction_id() {
    let err = parse_error(&["deposit", "1", "y", "1.0"]);

    assert!(matches!(err, ParseError::InvalidTransactionId(value) if value == "y"));
}

#[test]
fn deserialize_rejects_non_numeric_amount() {
    let err = parse_error(&["deposit", "1", "1", "abc"]);

    assert!(matches!(err, ParseError::InvalidAmount(value) if value == "abc"));
}

#[test]
fn deserialize_rejects_amount_precision() {
    let err = parse_error(&["deposit", "1", "1", "1.23456"]);

    assert!(matches!(err, ParseError::AmountPrecision(value) if value == "1.23456"));
}

#[test]
fn deserialize_rejects_negative_amount() {
    let err = parse_error(&["withdrawal", "1", "1", "-0.5"]);

    assert!(matches!(err, ParseError::NegativeAmount(value) if value == "-0.5"));
}

#[test]
fn deserialize_rejects_zero_amount() {
    assert!(matches!(
        parse_error(&["deposit", "1", "1", "0.0000"]),
        ParseError::ZeroAmount
    ));
}

#[test]
fn deserialize_accepts_largest_fixed_point_amount() {
    let tx = deserialize_transaction(&cells(&["deposit", "1", "1", "922337203685477.5807"]))
        .expect("i64::MAX fixed-point value should be valid");

    assert_eq!(tx.amount, Some(i64::MAX));
}

#[test]
fn deserialize_rejects_amount_overflow() {
    let err = parse_error(&["deposit", "1", "1", "922337203685477.5808"]);

    assert!(matches!(err, ParseError::AmountOverflow(value) if value == "922337203685477.5808"));
}

#[test]
fn header_and_blank_detection_trim_cells() {
    assert!(is_header(&cells(&[" type", " client ", "tx ", " amount"])));
    assert!(!is_header(&cells(&["type", "client", "tx"])));
    assert!(is_blank(&[]));
    assert!(is_blank(&cells(&["   "])));
    assert!(!is_blank(&cells(&["", "", ""])));
}

#[test]
fn format_amount_trims_trailing_zeros() {
    assert_eq!(format_amount(0), "0");
    assert_eq!(format_amount(1), "0.0001");
    assert_eq!(format_amount(500), "0.05");
    assert_eq!(format_amount(10_000), "1");
    assert_eq!(format_amount(12_340), "1.234");
    assert_eq!(format_amount(15_000), "1.5");
    assert_eq!(format_amount(-15_000), "-1.5");
}

#[test]
fn balance_row_derives_available_from_total_minus_held() {
    let row = balance_row(1, &account(35_000, 5_000, false));

    assert_eq!(
        row,
        BalanceRow {
            client: 1,
            available: "3".to_owned(),
            held: "0.5".to_owned(),
            total: "3.5".to_owned(),
            locked: false,
        }
    );
}

#[test]
fn write_balances_writes_header_for_empty_input() {
    let mut out = Vec::new();
    write_balances(&Balances::new(), &mut out).expect("write should succeed");

    assert_eq!(
        String::from_utf8(out).expect("output should be UTF-8"),
        "client,available,held,total,locked\n"
    );
}

#[test]
fn write_balances_serialises_accounts_in_client_order() {
    let mut balances = Balances::new();
    balances.insert_account_for_test(2, account(20_000, 0, true));
    balances.insert_account_for_test(1, account(35_000, 5_000, false));

    let mut out = Vec::new();
    write_balances(&balances, &mut out).expect("write should succeed");

    assert_eq!(
        String::from_utf8(out).expect("output should be UTF-8"),
        "client,available,held,total,locked\n\
         1,3,0.5,3.5,false\n\
         2,2,0,2,true\n"
    );
}

#[test]
fn stream_skips_optional_header() {
    assert_eq!(process_log("type,client,tx,amount\n"), "");
}

#[test]
fn stream_skips_header_with_whitespace_padding() {
    assert_eq!(process_log(" type , client , tx , amount \n"), "");
}

#[test]
fn stream_processes_input_without_header() {
    assert_eq!(process_log("deposit,1,1,1.0\n"), "");
}

#[test]
fn stream_skips_blank_lines() {
    assert_eq!(
        process_log("type,client,tx,amount\n\n\ndeposit,1,1,1.0\n\n"),
        ""
    );
}

#[test]
fn stream_logs_rejected_row_and_continues() {
    assert_eq!(
        process_log("deposit,1,1,abc\ndeposit,1,2,1.0\n"),
        "row 1: invalid_amount_not_numeric: abc\n"
    );
}

#[test]
fn stream_logs_field_count_errors() {
    assert_eq!(
        process_log("deposit,1,2\n"),
        "row 1: invalid_field_count: 3 fields\n"
    );
}

#[test]
fn stream_treats_header_after_first_row_as_data() {
    assert_eq!(
        process_log("deposit,1,1,1.0\ntype,client,tx,amount\n"),
        "row 2: invalid_unknown_type: type\n"
    );
}

#[test]
fn stream_ignores_dispute_amount_column() {
    assert_eq!(process_log("deposit,1,1,1.0\ndispute,1,1,abc\n"), "");
}
