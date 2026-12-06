//! Fixture-driven integration tests for the CSV pipeline.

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

fn process(input: &Path) -> String {
    let file = fs::File::open(input).expect("fixture input should open");
    let mut balances = Balances::new();
    let mut log = Vec::new();

    stream_transactions(file, &mut balances, &mut log).expect("fixture should stream");

    let mut output = Vec::new();
    write_balances(&balances, &mut output).expect("balances should write");

    String::from_utf8(output).expect("balances output should be UTF-8")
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
        let actual = process(&input);
        let expected =
            fs::read_to_string(&expected_path).expect("expected fixture output should be readable");

        if actual != expected {
            failures.push(format!(
                "{}\nexpected:\n{expected}\nactual:\n{actual}",
                input.display()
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
