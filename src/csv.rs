//! CSV transaction input and balances output.

use std::fmt;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use ::csv as csv_crate;
use csv_crate::{ReaderBuilder, Trim, WriterBuilder};

use crate::balances::{Balances, Outcome};
use crate::models::{
    Account, Amount, BalanceRow, ClientId, ImportError, Transaction, TransactionId, TransactionKind,
};

const COLUMNS_IN: [&str; 4] = ["type", "client", "tx", "amount"];
const COLUMNS_OUT: [&str; 5] = ["client", "available", "held", "total", "locked"];

/// Why an input row was rejected.
#[derive(Debug)]
#[non_exhaustive]
pub enum ParseError {
    /// Wrong number of fields.
    InvalidFieldCount {
        /// Number of fields found.
        count: usize,
    },
    /// Unknown transaction type.
    UnknownTransactionType(String),
    /// Non-numeric client identifier.
    InvalidClientId(String),
    /// Client identifier does not fit in a `u16`.
    ClientIdOverflow(String),
    /// Non-numeric transaction identifier.
    InvalidTransactionId(String),
    /// Non-numeric amount.
    InvalidAmount(String),
    /// More than four decimal places.
    AmountPrecision(String),
    /// Amount exceeds the fixed-point range.
    AmountOverflow(String),
    /// Negative amount.
    NegativeAmount(String),
    /// Zero amount.
    ZeroAmount,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFieldCount { count } => {
                write!(f, "invalid_field_count: {count} fields")
            }
            Self::UnknownTransactionType(value) => {
                write!(f, "invalid_unknown_type: {value}")
            }
            Self::InvalidClientId(value) => {
                write!(f, "invalid_ids_not_numeric: client={value}")
            }
            Self::ClientIdOverflow(value) => {
                write!(f, "invalid_client_overflow: {value}")
            }
            Self::InvalidTransactionId(value) => {
                write!(f, "invalid_ids_not_numeric: tx={value}")
            }
            Self::InvalidAmount(value) => {
                write!(f, "invalid_amount_not_numeric: {value}")
            }
            Self::AmountPrecision(value) => {
                write!(f, "invalid_amount_precision: {value}")
            }
            Self::AmountOverflow(value) => {
                write!(f, "invalid_amount_overflow: {value}")
            }
            Self::NegativeAmount(value) => {
                write!(f, "invalid_amount_negative: {value}")
            }
            Self::ZeroAmount => f.write_str("invalid_zero_amount"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Processes `path` and writes balances to `out`.
///
/// # Errors
///
/// Returns [`ImportError`] if input cannot be read or output cannot be written.
pub fn run(path: &Path, out: impl Write) -> Result<(), ImportError> {
    let file = File::open(path).map_err(|source| ImportError::Open {
        path: path.display().to_string(),
        source,
    })?;

    let stderr = std::io::stderr().lock();
    let mut balances = Balances::new();
    stream_transactions(file, &mut balances, stderr)?;
    write_balances(&balances, out)
}

/// Applies every row from `input`, logging rejected rows to `log_out`.
///
/// # Errors
///
/// Returns [`ImportError::Read`] if the input fails mid-stream.
pub fn stream_transactions(
    input: impl std::io::Read,
    balances: &mut Balances,
    mut log_out: impl Write,
) -> Result<(), ImportError> {
    let mut reader = ReaderBuilder::new()
        .trim(Trim::All)
        .flexible(true)
        .has_headers(false)
        .from_reader(input);

    for (index, record) in reader.byte_records().enumerate() {
        let record = match record {
            Ok(record) => record,
            Err(err) if matches!(err.kind(), csv_crate::ErrorKind::Io(_)) => {
                return Err(ImportError::Read(err));
            }
            Err(err) => {
                log_skip(&mut log_out, index + 1, &err);
                continue;
            }
        };

        let cells: Vec<String> = record
            .iter()
            .map(|field| String::from_utf8_lossy(field).into_owned())
            .collect();

        if index == 0 && is_header(&cells) {
            continue;
        }

        if is_blank(&cells) {
            continue;
        }

        let tx = match deserialize_transaction(&cells) {
            Ok(tx) => tx,
            Err(err) => {
                log_skip(&mut log_out, index + 1, &err);
                continue;
            }
        };

        match balances.apply(&tx) {
            Ok(Outcome::Applied) => {}
            Ok(Outcome::Ignored(reason)) => log_skip(&mut log_out, index + 1, &reason),
            Err(err) => log_skip(&mut log_out, index + 1, &err),
        }
    }

    Ok(())
}

/// Parses one CSV row into a transaction.
///
/// # Errors
///
/// Returns [`ParseError`] when the row is malformed or invalid.
pub fn deserialize_transaction(cells: &[String]) -> Result<Transaction, ParseError> {
    if cells.len() < 3 || cells.len() > 4 {
        return Err(ParseError::InvalidFieldCount { count: cells.len() });
    }

    let kind = parse_transaction_kind(cell(cells, 0)?.trim())?;

    if matches!(kind, TransactionKind::Deposit | TransactionKind::Withdrawal) && cells.len() != 4 {
        return Err(ParseError::InvalidFieldCount { count: cells.len() });
    }

    let client = parse_client_id(cell(cells, 1)?.trim())?;
    let tx_id = parse_transaction_id(cell(cells, 2)?.trim())?;

    let amount = match kind {
        TransactionKind::Deposit | TransactionKind::Withdrawal => {
            Some(parse_amount(cell(cells, 3)?.trim())?)
        }
        TransactionKind::Dispute | TransactionKind::Resolve | TransactionKind::Chargeback => None,
    };

    Ok(Transaction {
        kind,
        client,
        tx_id,
        amount,
    })
}

/// Writes balances as CSV, including the header.
///
/// # Errors
///
/// Returns [`ImportError`] if serialization or flushing fails.
pub fn write_balances(balances: &Balances, out: impl Write) -> Result<(), ImportError> {
    let mut writer = WriterBuilder::new()
        .has_headers(false)
        .from_writer(BufWriter::new(out));

    writer
        .write_record(COLUMNS_OUT)
        .map_err(ImportError::Write)?;

    for (client, account) in balances.accounts() {
        writer
            .serialize(balance_row(client, account))
            .map_err(ImportError::Write)?;
    }

    writer.flush().map_err(ImportError::Finish)
}

fn cell(cells: &[String], index: usize) -> Result<&str, ParseError> {
    cells
        .get(index)
        .map(String::as_str)
        .ok_or(ParseError::InvalidFieldCount { count: cells.len() })
}

fn is_header(cells: &[String]) -> bool {
    cells.len() == COLUMNS_IN.len()
        && cells
            .iter()
            .zip(COLUMNS_IN)
            .all(|(cell, expected)| cell.trim() == expected)
}

fn is_blank(cells: &[String]) -> bool {
    cells.is_empty() || (cells.len() == 1 && cells[0].trim().is_empty())
}

fn log_skip(log_out: &mut impl Write, row: usize, reason: impl fmt::Display) {
    let _ = writeln!(log_out, "row {row}: {reason}");
}

fn parse_transaction_kind(value: &str) -> Result<TransactionKind, ParseError> {
    match value {
        "deposit" => Ok(TransactionKind::Deposit),
        "withdrawal" => Ok(TransactionKind::Withdrawal),
        "dispute" => Ok(TransactionKind::Dispute),
        "resolve" => Ok(TransactionKind::Resolve),
        "chargeback" => Ok(TransactionKind::Chargeback),
        other => Err(ParseError::UnknownTransactionType(other.to_owned())),
    }
}

fn parse_client_id(value: &str) -> Result<ClientId, ParseError> {
    let value = value.trim();
    let digits = value.strip_prefix('+').unwrap_or(value);

    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ParseError::InvalidClientId(value.to_owned()));
    }

    let parsed = digits
        .parse::<u128>()
        .map_err(|_| ParseError::ClientIdOverflow(value.to_owned()))?;

    ClientId::try_from(parsed).map_err(|_| ParseError::ClientIdOverflow(value.to_owned()))
}

fn parse_transaction_id(value: &str) -> Result<TransactionId, ParseError> {
    let value = value.trim();
    value
        .parse::<TransactionId>()
        .map_err(|_| ParseError::InvalidTransactionId(value.to_owned()))
}

fn parse_amount(value: &str) -> Result<Amount, ParseError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(ParseError::InvalidAmount(value.to_owned()));
    }

    let (negative, magnitude) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value.strip_prefix('+').unwrap_or(value)),
    };

    if magnitude.is_empty() {
        return Err(ParseError::InvalidAmount(value.to_owned()));
    }

    let (whole, fraction) = magnitude.split_once('.').unwrap_or((magnitude, ""));

    if whole.is_empty() && fraction.is_empty() {
        return Err(ParseError::InvalidAmount(value.to_owned()));
    }
    if !whole.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(ParseError::InvalidAmount(value.to_owned()));
    }
    if fraction.len() > 4 {
        return Err(ParseError::AmountPrecision(value.to_owned()));
    }

    let mut scaled: u128 = 0;
    for byte in whole.bytes() {
        scaled = scaled
            .checked_mul(10)
            .and_then(|value| value.checked_add(u128::from(byte - b'0')))
            .ok_or_else(|| ParseError::AmountOverflow(value.to_owned()))?;
    }
    scaled = scaled
        .checked_mul(10_000)
        .ok_or_else(|| ParseError::AmountOverflow(value.to_owned()))?;

    let mut fractional: u128 = 0;
    for byte in fraction.bytes() {
        fractional = fractional * 10 + u128::from(byte - b'0');
    }
    for _ in fraction.len()..4 {
        fractional *= 10;
    }

    scaled = scaled
        .checked_add(fractional)
        .ok_or_else(|| ParseError::AmountOverflow(value.to_owned()))?;

    if scaled == 0 {
        return Err(ParseError::ZeroAmount);
    }
    if negative {
        return Err(ParseError::NegativeAmount(value.to_owned()));
    }

    i64::try_from(scaled).map_err(|_| ParseError::AmountOverflow(value.to_owned()))
}

fn format_amount(amount: Amount) -> String {
    let negative = amount < 0;
    let magnitude = amount.unsigned_abs();
    let whole = magnitude / 10_000;
    let fraction = magnitude % 10_000;

    if fraction == 0 {
        return if negative {
            format!("-{whole}")
        } else {
            whole.to_string()
        };
    }

    let mut text = format!("{whole}.{fraction:04}");
    let end = text.trim_end_matches('0').len();
    text.truncate(end);
    if negative {
        text.insert(0, '-');
    }
    text
}

fn balance_row(client: ClientId, account: &Account) -> BalanceRow {
    BalanceRow {
        client,
        available: format_amount(account.total - account.held),
        held: format_amount(account.held),
        total: format_amount(account.total),
        locked: account.locked,
    }
}

#[cfg(test)]
mod tests;
