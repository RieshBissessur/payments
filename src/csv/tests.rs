use std::io::{self, Cursor, Read, Write};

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

/// Streams `input` expecting a hard failure, returning the error.
fn stream_error(input: &str) -> ImportError {
    let mut balances = Balances::new();
    let mut log = Vec::new();
    stream_transactions(Cursor::new(input.as_bytes()), &mut balances, &mut log)
        .expect_err("streaming should fail")
}

/// Streams `input` and returns the balances CSV, so tests can assert both
/// the applied output and the skip reasons via [`process_log`].
fn process_output(input: &str) -> String {
    let mut balances = Balances::new();
    let mut log = Vec::new();
    stream_transactions(Cursor::new(input.as_bytes()), &mut balances, &mut log)
        .expect("streaming should not fail");

    let mut out = Vec::new();
    write_balances(&balances, &mut out).expect("balances should write");

    String::from_utf8(out).expect("output should be UTF-8")
}

fn account(total: Amount, held: Amount, locked: bool) -> Account {
    Account {
        total,
        held,
        locked,
    }
}

struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("write boom"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct FailingFlush;

impl Write for FailingFlush {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("flush boom"))
    }
}

struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("read boom"))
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
    let tx = deserialize_transaction(&cells(&["deposit", "1", "1", "1844674407370955.1615"]))
        .expect("u64::MAX fixed-point value should be valid");

    assert_eq!(tx.amount, Some(u64::MAX));
}

#[test]
fn deserialize_rejects_amount_overflow() {
    let err = parse_error(&["deposit", "1", "1", "1844674407370955.1616"]);

    assert!(matches!(err, ParseError::AmountOverflow(value) if value == "1844674407370955.1616"));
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

#[test]
fn deserialize_accepts_leading_plus_on_client() {
    let tx = deserialize_transaction(&cells(&["deposit", "+42", "1", "1.0"]))
        .expect("plus-prefixed client should be valid");

    assert_eq!(tx.client, 42);
}

#[test]
fn deserialize_rejects_empty_client() {
    let err = parse_error(&["deposit", "", "1", "1.0"]);

    assert!(matches!(err, ParseError::InvalidClientId(value) if value.is_empty()));
}

#[test]
fn deserialize_rejects_plus_only_client() {
    let err = parse_error(&["deposit", "+", "1", "1.0"]);

    assert!(matches!(err, ParseError::InvalidClientId(value) if value == "+"));
}

#[test]
fn deserialize_rejects_empty_transaction_id() {
    let err = parse_error(&["deposit", "1", "", "1.0"]);

    assert!(matches!(err, ParseError::InvalidTransactionId(value) if value.is_empty()));
}

#[test]
fn deserialize_rejects_transaction_id_overflow() {
    let err = parse_error(&["deposit", "1", "4294967296", "1.0"]);

    assert!(matches!(err, ParseError::InvalidTransactionId(value) if value == "4294967296"));
}

#[test]
fn deserialize_rejects_malformed_amounts() {
    for value in ["", "+", "-", ".", "1.2.3", "-+1"] {
        let err = parse_error(&["deposit", "1", "1", value]);
        assert!(
            matches!(err, ParseError::InvalidAmount(rejected) if rejected == value),
            "amount {value:?} should be rejected"
        );
    }
}

#[test]
fn deserialize_reports_zero_before_negativity_for_negative_zero() {
    assert!(matches!(
        parse_error(&["deposit", "1", "1", "-0.0000"]),
        ParseError::ZeroAmount
    ));
}

#[test]
fn deserialize_rejects_amounts_beyond_u64_during_accumulation() {
    let err = parse_error(&[
        "deposit",
        "1",
        "1",
        "340282366920938463463374607431768211456",
    ]);

    assert!(
        matches!(err, ParseError::AmountOverflow(value) if value == "340282366920938463463374607431768211456")
    );
}

#[test]
fn log_skip_writes_the_row_number_and_reason() {
    let mut log = Vec::new();

    log_skip(&mut log, 4, crate::balances::Reason::Duplicate);

    assert_eq!(
        String::from_utf8(log).expect("log should be UTF-8"),
        "row 4: duplicate\n"
    );
}

#[test]
fn log_skip_ignores_writer_failures() {
    log_skip(&mut FailingWriter, 1, crate::balances::Reason::Locked);
}

#[test]
fn stream_logs_apply_errors() {
    assert_eq!(
        process_log("withdrawal,1,1,1.0\n"),
        "row 1: unknown_client: 1\n"
    );
}

#[test]
fn stream_logs_ignored_reasons() {
    assert_eq!(
        process_log("deposit,1,1,1.0\ndeposit,1,1,1.0\n"),
        "row 2: duplicate\n"
    );
    assert_eq!(
        process_log("deposit,1,1,2.0\ndispute,1,1\nchargeback,1,1\nwithdrawal,1,2,1.0\n"),
        "row 4: locked\n"
    );
}

#[test]
fn stream_reports_read_failures() {
    let mut balances = Balances::new();
    let mut log = Vec::new();

    let err =
        stream_transactions(FailingReader, &mut balances, &mut log).expect_err("read should fail");

    assert!(matches!(err, ImportError::Read(_)));
}

#[test]
fn write_balances_reports_serialisation_failures() {
    let mut balances = Balances::new();
    for client in 0..2_000 {
        balances.insert_account_for_test(client, account(10_000, 0, false));
    }

    let err = write_balances(&balances, FailingWriter).expect_err("writer should fail");

    assert!(matches!(err, ImportError::Write(_)));
}

#[test]
fn write_balances_reports_flush_failures() {
    let mut balances = Balances::new();
    balances.insert_account_for_test(1, account(10_000, 0, false));

    let err = write_balances(&balances, FailingFlush).expect_err("flush should fail");

    assert!(matches!(err, ImportError::Finish(_)));
}

#[test]
fn run_reports_open_failures() {
    let path = std::env::temp_dir().join(format!("payments-missing-{}.csv", std::process::id()));
    let mut out = Vec::new();

    let err = run(&path, &mut out).expect_err("missing file should fail");

    assert!(matches!(err, ImportError::Open { path: _, source: _ }));
}

#[test]
fn deserialize_rejects_negative_and_decimal_clients() {
    for value in ["-1", "1.5"] {
        let err = parse_error(&["deposit", value, "1", "1.0"]);
        assert!(
            matches!(err, ParseError::InvalidClientId(rejected) if rejected == value),
            "client {value:?} should be rejected"
        );
    }
}

#[test]
fn deserialize_rejects_decimal_transaction_id() {
    let err = parse_error(&["deposit", "1", "1.0", "1.0"]);

    assert!(matches!(err, ParseError::InvalidTransactionId(value) if value == "1.0"));
}

#[test]
fn deserialize_rejects_empty_amount_on_monetary_rows() {
    let err = parse_error(&["deposit", "1", "1", ""]);

    assert!(matches!(err, ParseError::InvalidAmount(value) if value.is_empty()));
}

#[test]
fn stream_handles_an_empty_input() {
    assert_eq!(process_log(""), "");
}

#[test]
fn stream_ignores_whitespace_only_lines() {
    assert_eq!(process_log("  \n\t\ndeposit,1,1,1.0\n"), "");
}

#[test]
fn stream_skips_an_uppercase_header_row() {
    assert_eq!(process_log("TYPE,CLIENT,TX,AMOUNT\n"), "");
}

#[test]
fn stream_fails_on_a_reordered_header_row() {
    let err = stream_error("client,type,tx,amount\n");

    assert!(matches!(err, ImportError::BadHeader { header } if header == "client,type,tx,amount"));
}

#[test]
fn stream_fails_on_any_header_permutation() {
    for input in ["tx,client,type,amount\n", "amount,tx,client,type\n"] {
        let err = stream_error(input);

        assert!(
            matches!(err, ImportError::BadHeader { .. }),
            "header {input:?} should be rejected"
        );
    }
}

#[test]
fn stream_fails_on_a_misordered_header_regardless_of_case() {
    let err = stream_error("CLIENT,TYPE,TX,AMOUNT\n");

    assert!(matches!(err, ImportError::BadHeader { .. }));
}

#[test]
fn stream_fails_on_a_misordered_header_with_whitespace_padding() {
    let err = stream_error("  client ,  type ,tx , amount \n");

    assert!(matches!(err, ImportError::BadHeader { header } if header == "client,type,tx,amount"));
}

#[test]
fn stream_fails_before_applying_any_row_after_a_misordered_header() {
    let mut balances = Balances::new();
    let mut log = Vec::new();
    let err = stream_transactions(
        Cursor::new(b"client,type,tx,amount\ndeposit,1,1,1.5\n".as_slice()),
        &mut balances,
        &mut log,
    );

    assert!(matches!(err, Err(ImportError::BadHeader { .. })));
    assert!(balances.accounts().next().is_none());
    assert!(String::from_utf8(log).is_ok_and(|log| log.is_empty()));
}

#[test]
fn stream_treats_a_misordered_header_after_the_first_row_as_data() {
    assert_eq!(
        process_log("deposit,1,1,1.0\nclient,type,tx,amount\n"),
        "row 2: invalid_unknown_type: client\n"
    );
}

#[test]
fn stream_rejects_a_header_row_with_an_extra_column() {
    assert_eq!(
        process_log("type,client,tx,amount,extra\n"),
        "row 1: invalid_field_count: 5 fields\n"
    );
}

#[test]
fn stream_rejects_a_header_row_missing_a_column() {
    assert_eq!(
        process_log("type,client,tx\n"),
        "row 1: invalid_unknown_type: type\n"
    );
}

#[test]
fn stream_rejects_column_names_in_data_positions() {
    assert_eq!(
        process_log("deposit,client,tx,amount\n"),
        "row 1: invalid_ids_not_numeric: client=client\n"
    );
}

#[test]
fn stream_rejects_a_row_with_a_trailing_empty_field() {
    assert_eq!(
        process_log("deposit,1,1,1.0,\n"),
        "row 1: invalid_field_count: 5 fields\n"
    );
}

#[test]
fn stream_rejects_a_wide_row_and_keeps_streaming() {
    let wide = vec!["x"; 1_000].join(",");
    assert_eq!(
        process_log(&format!("{wide}\ndeposit,1,1,1.0\n")),
        "row 1: invalid_field_count: 1000 fields\n"
    );
}

#[test]
fn stream_rejects_a_wide_first_row_without_header_logic() {
    // Even if the extra columns contain the header names, a wider-than-
    // schema first row is a field-count rejection, not a header match.
    let wide = format!("{},extra\n", COLUMNS_IN.join(","));
    assert_eq!(process_log(&wide), "row 1: invalid_field_count: 5 fields\n");
}

#[test]
fn stream_rejects_a_thousands_separated_amount() {
    assert_eq!(
        process_log("deposit,1,1,1,5\n"),
        "row 1: invalid_field_count: 5 fields\n"
    );
}

#[test]
fn stream_rejects_an_empty_amount_on_a_monetary_row() {
    assert_eq!(
        process_log("deposit,1,1,\n"),
        "row 1: invalid_amount_not_numeric: \n"
    );
}

#[test]
fn stream_accepts_mixed_case_transaction_kinds() {
    assert_eq!(
        process_output("dEpOsIt,1,1,1.5\ndIsPuTe,1,1\nChArGeBaCk,1,1\n"),
        "client,available,held,total,locked\n1,0,0,0,true\n"
    );
}

#[test]
fn stream_treats_an_uppercase_header_after_the_first_row_as_data() {
    assert_eq!(
        process_log("deposit,1,1,1.0\nTYPE,CLIENT,TX,AMOUNT\n"),
        "row 2: invalid_unknown_type: TYPE\n"
    );
}

#[test]
fn stream_rejects_signed_and_decimal_clients() {
    assert_eq!(
        process_log("deposit,-1,1,1.0\ndeposit,1.5,2,1.0\n"),
        "row 1: invalid_ids_not_numeric: client=-1\n\
         row 2: invalid_ids_not_numeric: client=1.5\n"
    );
}

#[test]
fn stream_rejects_decimal_transaction_ids() {
    assert_eq!(
        process_log("deposit,1,1.0,1.0\n"),
        "row 1: invalid_ids_not_numeric: tx=1.0\n"
    );
}

#[test]
fn stream_rejects_a_row_quoted_as_a_single_field() {
    assert_eq!(
        process_log("\"deposit,1,1,1.0\"\n"),
        "row 1: invalid_field_count: 1 fields\n"
    );
}

#[test]
fn run_processes_an_input_file() {
    let path = std::env::temp_dir().join(format!("payments-run-{}.csv", std::process::id()));
    std::fs::write(&path, "type,client,tx,amount\ndeposit,1,1,1.5\n")
        .expect("temp input should write");

    let mut out = Vec::new();
    let result = run(&path, &mut out);
    let _ = std::fs::remove_file(&path);

    result.expect("run should succeed");
    assert_eq!(
        String::from_utf8(out).expect("output should be UTF-8"),
        "client,available,held,total,locked\n1,1.5,0,1.5,false\n"
    );
}

#[test]
fn deserialize_accepts_uppercase_kinds() {
    assert_eq!(
        deserialize_transaction(&cells(&["DEPOSIT", "1", "1", "1.0"]))
            .expect("uppercase deposit should be valid")
            .kind,
        TransactionKind::Deposit
    );
    assert_eq!(
        deserialize_transaction(&cells(&["WITHDRAWAL", "1", "1", "1.0"]))
            .expect("uppercase withdrawal should be valid")
            .kind,
        TransactionKind::Withdrawal
    );
}

#[test]
fn deserialize_accepts_uppercase_and_mixed_case_dispute_class_kinds() {
    for (kind, expected) in [
        ("DISPUTE", TransactionKind::Dispute),
        ("ResOlve", TransactionKind::Resolve),
        ("ChArGeBaCk", TransactionKind::Chargeback),
    ] {
        let tx = deserialize_transaction(&cells(&[kind, "1", "1"]))
            .unwrap_or_else(|err| panic!("kind {kind} should be valid: {err}"));

        assert_eq!(tx.kind, expected);
    }
}

#[test]
fn deserialize_reports_the_original_casing_of_unknown_types() {
    let err = parse_error(&["TRANSFER", "1", "1", "1.0"]);

    assert!(matches!(err, ParseError::UnknownTransactionType(value) if value == "TRANSFER"));
}

#[test]
fn stream_accepts_uppercase_headers() {
    assert_eq!(process_log("TYPE,CLIENT,TX,AMOUNT\n"), "");
}

#[test]
fn stream_accepts_a_mixed_case_header_row() {
    assert_eq!(process_log("Type,Client,Tx,Amount\n"), "");
}

#[test]
fn stream_accepts_uppercase_transaction_kinds() {
    assert_eq!(
        process_output("DEPOSIT,1,1,1.5\nWITHDRAWAL,1,2,0.5\n"),
        "client,available,held,total,locked\n1,1,0,1,false\n"
    );
}

#[test]
fn stream_accepts_a_utf8_bom_before_the_header() {
    assert_eq!(
        process_output("\u{feff}type,client,tx,amount\ndeposit,1,1,1.5\n"),
        "client,available,held,total,locked\n1,1.5,0,1.5,false\n"
    );
}

#[test]
fn stream_accepts_a_utf8_bom_before_the_first_data_row() {
    assert_eq!(
        process_output("\u{feff}deposit,1,1,1.5\n"),
        "client,available,held,total,locked\n1,1.5,0,1.5,false\n"
    );
}

#[test]
fn stream_skips_a_bom_only_file() {
    assert_eq!(
        process_output("\u{feff}"),
        "client,available,held,total,locked\n"
    );
}

#[test]
fn stream_accepts_crlf_line_endings() {
    assert_eq!(
        process_output("type,client,tx,amount\r\ndeposit,1,1,1.5\r\nwithdrawal,1,2,0.5\r\n"),
        "client,available,held,total,locked\n1,1,0,1,false\n"
    );
}

#[test]
fn stream_accepts_lone_carriage_returns() {
    assert_eq!(
        process_output("deposit,1,1,1.5\rwithdrawal,1,2,0.5\r"),
        "client,available,held,total,locked\n1,1,0,1,false\n"
    );
}

#[test]
fn stream_accepts_input_without_a_trailing_newline() {
    assert_eq!(
        process_output("deposit,1,1,1.5"),
        "client,available,held,total,locked\n1,1.5,0,1.5,false\n"
    );
}

#[test]
fn stream_accepts_nbsp_padding_around_fields() {
    assert_eq!(
        process_output("\u{a0}deposit\u{a0},1,1,\u{a0}1.5\u{a0}\n"),
        "client,available,held,total,locked\n1,1.5,0,1.5,false\n"
    );
}

#[test]
fn stream_accepts_an_nbsp_padded_header() {
    assert_eq!(process_log("\u{a0}type\u{a0}, client ,tx,amount\n"), "");
}

#[test]
fn stream_rejects_a_zero_width_space_in_a_kind() {
    // ZWSP is invisible but not whitespace, so it must be reported rather
    // than silently accepted.
    assert_eq!(
        process_log("\u{200b}deposit,1,1,1.0\n"),
        "row 1: invalid_unknown_type: \u{200b}deposit\n"
    );
}
