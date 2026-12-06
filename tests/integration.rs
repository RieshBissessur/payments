//! Single integration suite: fixture replay, pipeline edge cases, and the
//! real CLI binary.
//!
//! One test binary keeps the integration coverage in one place: fixtures
//! pin byte-exact balances (and optional skip logs), the edge-case tests
//! assert balances and skip reasons together, and the CLI tests check
//! exit codes and stdout/stderr separation of the actual binary.

use std::io::Cursor;

use payments::balances::Balances;
use payments::csv::{stream_transactions, write_balances};

/// Streams `input` through the pipeline, returning `(balances_csv, skip_log)`.
fn run_pipeline(input: &str) -> (String, String) {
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

mod edge_cases {
    use super::run_pipeline;

    #[test]
    fn a_skipped_deposit_leaves_nothing_to_withdraw() {
        let input = "\
type,client,tx,amount
deposit,1,1,abc
withdrawal,1,2,1.0
deposit,1,3,2.0
withdrawal,1,4,1.0
";
        let (output, log) = run_pipeline(input);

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
        let (output, log) = run_pipeline(input);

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
        let (output, log) = run_pipeline(input);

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
        let (output, log) = run_pipeline(input);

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
        let (output, log) = run_pipeline(input);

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
        let (output, log) = run_pipeline(input);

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
}

mod fixtures {
    use std::fs;
    use std::path::{Path, PathBuf};

    use payments::balances::Balances;
    use payments::csv::{stream_transactions, write_balances};

    fn fixture_pairs(data_dir: &Path) -> Vec<(PathBuf, PathBuf)> {
        let mut inputs: Vec<PathBuf> = fs::read_dir(data_dir)
            .expect("tests/data should be readable")
            .map(|entry| entry.expect("directory entry should be readable").path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.ends_with(".input.csv"))
            })
            .collect();
        inputs.sort();

        inputs
            .into_iter()
            .map(|input| {
                let input_name = input
                    .file_name()
                    .and_then(|name| name.to_str())
                    .expect("fixture should have a UTF-8 file name");
                let expected_name = format!(
                    "{}.expected.csv",
                    input_name
                        .strip_suffix(".input.csv")
                        .expect("fixture should end with .input.csv")
                );
                let expected_path = input.with_file_name(expected_name);
                (input, expected_path)
            })
            .collect()
    }

    /// Processes one fixture, returning `(balances_csv, skip_log)`.
    fn process(input: &Path) -> (String, String) {
        let file = fs::File::open(input).expect("fixture input should open");
        let mut balances = Balances::new();
        let mut log = Vec::new();

        stream_transactions(file, &mut balances, &mut log).expect("fixture should stream");

        let mut output = Vec::new();
        write_balances(&balances, &mut output).expect("balances should write");

        (
            String::from_utf8(output).expect("balances output should be UTF-8"),
            String::from_utf8(log).expect("skip log should be UTF-8"),
        )
    }

    #[test]
    fn every_fixture_matches_its_expected_balances() {
        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        let pairs = fixture_pairs(&data_dir);

        assert!(
            !pairs.is_empty(),
            "no fixtures found in {}",
            data_dir.display()
        );

        let mut failures = Vec::new();

        for (input, expected_path) in pairs {
            let (actual, actual_log) = process(&input);
            let expected = fs::read_to_string(&expected_path)
                .expect("expected fixture output should be readable");

            if actual != expected {
                failures.push(format!(
                    "{}\nexpected:\n{expected}\nactual:\n{actual}",
                    input.display()
                ));
            }

            // Every fixture must pin its skip log, empty or not.
            let log_path = input.with_file_name(format!(
                "{}.expected.log",
                input
                    .file_name()
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.strip_suffix(".input.csv"))
                    .expect("fixture should have a UTF-8 file name ending in .input.csv")
            ));
            let expected_log = match fs::read_to_string(&log_path) {
                Ok(log) => log,
                Err(_) => {
                    failures.push(format!(
                        "{} is missing — every fixture must pin its skip log",
                        log_path.display()
                    ));
                    continue;
                }
            };

            if actual_log != expected_log {
                failures.push(format!(
                    "{}\nexpected log:\n{expected_log}\nactual log:\n{actual_log}",
                    log_path.display()
                ));
            }
        }

        assert!(
            failures.is_empty(),
            "{} fixture(s) failed:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}

mod cli {
    use std::path::PathBuf;
    use std::process::{Command, Output};

    const BINARY: &str = env!("CARGO_BIN_EXE_payments");

    fn run(args: &[&str]) -> Output {
        Command::new(BINARY)
            .args(args)
            .output()
            .expect("binary should run")
    }

    fn stdout(output: &Output) -> String {
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    fn temp_input(name: &str, contents: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("payments-cli-{name}-{}.csv", std::process::id()));
        std::fs::write(&path, contents).expect("temp input should write");
        path
    }

    #[test]
    fn cli_processes_a_file_to_stdout() {
        let path = temp_input("ok", "deposit,1,1,1.5\n");
        let output = run(&[path.to_str().expect("path should be UTF-8")]);
        let _ = std::fs::remove_file(&path);

        assert!(output.status.success());
        assert_eq!(
            stdout(&output),
            "client,available,held,total,locked\n1,1.5,0,1.5,false\n"
        );
        assert_eq!(stderr(&output), "");
    }

    #[test]
    fn cli_reports_usage_without_arguments() {
        let output = run(&[]);

        assert_eq!(output.status.code(), Some(2));
        assert_eq!(stdout(&output), "");
        assert_eq!(stderr(&output), "usage: payments <tx.csv>\n");
    }

    #[test]
    fn cli_rejects_extra_arguments() {
        let path = temp_input("extra", "deposit,1,1,1.5\n");
        let output = run(&[path.to_str().expect("path should be UTF-8"), "extra"]);
        let _ = std::fs::remove_file(&path);

        assert_eq!(output.status.code(), Some(2));
        assert_eq!(stdout(&output), "");
        assert_eq!(stderr(&output), "usage: payments <tx.csv>\n");
    }

    #[test]
    fn cli_fails_for_a_missing_file() {
        let missing =
            std::env::temp_dir().join(format!("payments-cli-missing-{}.csv", std::process::id()));

        let output = run(&[missing.to_str().expect("path should be UTF-8")]);

        assert_eq!(output.status.code(), Some(1));
        assert_eq!(stdout(&output), "");
        assert!(stderr(&output).starts_with("error: could not open input file"));
    }

    #[test]
    fn cli_logs_rejected_rows_to_stderr_and_keeps_stdout_clean() {
        let path = temp_input("rejects", "deposit,1,1,abc\ndeposit,1,2,1.5\n");
        let output = run(&[path.to_str().expect("path should be UTF-8")]);
        let _ = std::fs::remove_file(&path);

        assert!(output.status.success());
        assert_eq!(
            stdout(&output),
            "client,available,held,total,locked\n1,1.5,0,1.5,false\n"
        );
        assert_eq!(stderr(&output), "row 1: invalid_amount_not_numeric: abc\n");
    }

    #[test]
    fn cli_fails_when_the_header_order_is_wrong() {
        let path = temp_input("header-order", "client,type,tx,amount\ndeposit,1,1,1.5\n");
        let output = run(&[path.to_str().expect("path should be UTF-8")]);
        let _ = std::fs::remove_file(&path);

        assert_eq!(output.status.code(), Some(1));
        assert_eq!(stdout(&output), "");
        assert!(
            stderr(&output).starts_with("error: input header columns are out of order"),
            "stderr was: {}",
            stderr(&output)
        );
    }

    #[test]
    fn cli_accepts_case_insensitive_input() {
        let path = temp_input("case", "DEPOSIT,1,1,1.5\ndIsPuTe,1,1\nChArGeBaCk,1,1\n");
        let output = run(&[path.to_str().expect("path should be UTF-8")]);
        let _ = std::fs::remove_file(&path);

        assert!(output.status.success());
        assert_eq!(
            stdout(&output),
            "client,available,held,total,locked\n1,0,0,0,true\n"
        );
        assert_eq!(stderr(&output), "");
    }
}
