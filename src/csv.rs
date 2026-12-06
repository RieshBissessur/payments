//! CSV transaction input and balances output.

use std::fmt;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use ::csv::{ReaderBuilder, Trim, WriterBuilder};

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

    // Skips go to stderr so stdout carries only the balances CSV.
    let stderr = std::io::stderr().lock();
    let mut log = BufWriter::new(stderr);
    let mut balances = Balances::new();
    stream_transactions(file, &mut balances, &mut log)?;
    write_balances(&balances, out)
}

/// Applies every row from `input`, logging rejected rows to `log_out`.
///
/// # Errors
///
/// Returns [`ImportError::Read`] if the input fails mid-stream, or
/// [`ImportError::BadHeader`] when the first row lists the expected columns
/// in the wrong order.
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
            Err(err) if err.is_io_error() => return Err(ImportError::Read(err)),
            Err(err) => {
                log_skip(&mut log_out, index + 1, &err);
                continue;
            }
        };

        // defensive: over-wide rows are rejected
        if record.len() > COLUMNS_IN.len() {
            log_skip(
                &mut log_out,
                index + 1,
                &ParseError::InvalidFieldCount {
                    count: record.len(),
                },
            );
            continue;
        }

        let cells: Vec<String> = record
            .iter()
            .map(|field| String::from_utf8_lossy(field).into_owned())
            .collect();

        if index == 0 {
            if is_header(&cells) {
                continue;
            }

            if is_misordered_header(&cells) {
                return Err(ImportError::BadHeader {
                    header: cells.join(","),
                });
            }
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
            Outcome::Applied => {}
            Outcome::Ignored(reason) => log_skip(&mut log_out, index + 1, &reason),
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
    let (kind, client, tx_id, amount) = match cells {
        [kind, client, tx_id, amount] => (kind, client, tx_id, Some(amount)),
        [kind, client, tx_id] => (kind, client, tx_id, None),
        _ => return Err(ParseError::InvalidFieldCount { count: cells.len() }),
    };

    let kind = parse_transaction_kind(kind.trim())?;
    let client = parse_client_id(client.trim())?;
    let tx_id = parse_transaction_id(tx_id.trim())?;

    let amount = match kind {
        TransactionKind::Deposit | TransactionKind::Withdrawal => {
            let amount = match amount {
                Some(amount) => amount,
                None => return Err(ParseError::InvalidFieldCount { count: cells.len() }),
            };
            Some(parse_amount(amount.trim())?)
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

fn is_header(cells: &[String]) -> bool {
    cells.len() == COLUMNS_IN.len()
        && cells
            .iter()
            .zip(COLUMNS_IN)
            .all(|(cell, expected)| cell.trim().eq_ignore_ascii_case(expected))
}

/// Whether `cells` lists exactly the expected input columns, but in the
/// wrong order — an ordering that would silently misassign every field.
fn is_misordered_header(cells: &[String]) -> bool {
    cells.len() == COLUMNS_IN.len()
        && COLUMNS_IN.iter().all(|expected| {
            cells
                .iter()
                .any(|cell| cell.trim().eq_ignore_ascii_case(expected))
        })
}

fn is_blank(cells: &[String]) -> bool {
    cells.is_empty() || (cells.len() == 1 && cells[0].trim().is_empty())
}

fn log_skip(log_out: &mut impl Write, row: usize, reason: impl fmt::Display) {
    let _ = writeln!(log_out, "row {row}: {reason}");
}

fn parse_transaction_kind(value: &str) -> Result<TransactionKind, ParseError> {
    let normalized = value.to_ascii_lowercase();
    match normalized.as_str() {
        "deposit" => Ok(TransactionKind::Deposit),
        "withdrawal" => Ok(TransactionKind::Withdrawal),
        "dispute" => Ok(TransactionKind::Dispute),
        "resolve" => Ok(TransactionKind::Resolve),
        "chargeback" => Ok(TransactionKind::Chargeback),
        _ => Err(ParseError::UnknownTransactionType(value.to_owned())),
    }
}

fn parse_client_id(value: &str) -> Result<ClientId, ParseError> {
    let value = value.trim();
    let digits = match value.strip_prefix('+') {
        Some(digits) => digits,
        None => value,
    };

    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ParseError::InvalidClientId(value.to_owned()));
    }

    let mut parsed: ClientId = 0;
    for byte in digits.bytes() {
        parsed = match parsed
            .checked_mul(10)
            .and_then(|next| next.checked_add(u16::from(byte - b'0')))
        {
            Some(next) => next,
            None => return Err(ParseError::ClientIdOverflow(value.to_owned())),
        };
    }

    Ok(parsed)
}

fn parse_transaction_id(value: &str) -> Result<TransactionId, ParseError> {
    let value = value.trim();
    let digits = match value.strip_prefix('+') {
        Some(digits) => digits,
        None => value,
    };

    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ParseError::InvalidTransactionId(value.to_owned()));
    }

    let mut parsed: TransactionId = 0;
    for byte in digits.bytes() {
        parsed = match parsed
            .checked_mul(10)
            .and_then(|next| next.checked_add(u32::from(byte - b'0')))
        {
            Some(next) => next,
            None => return Err(ParseError::InvalidTransactionId(value.to_owned())),
        };
    }

    Ok(parsed)
}

fn parse_amount(value: &str) -> Result<Amount, ParseError> {
    let value = value.trim();

    let (negative, magnitude) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => match value.strip_prefix('+') {
            Some(rest) => (false, rest),
            None => (false, value),
        },
    };

    if magnitude.is_empty() {
        return Err(ParseError::InvalidAmount(value.to_owned()));
    }

    let (whole, fraction) = match magnitude.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (magnitude, ""),
    };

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

    let mut scaled: Amount = 0;
    for byte in whole.bytes() {
        scaled = match scaled
            .checked_mul(10)
            .and_then(|next| next.checked_add(u64::from(byte - b'0')))
        {
            Some(next) => next,
            None => return Err(ParseError::AmountOverflow(value.to_owned())),
        };
    }
    scaled = match scaled.checked_mul(10_000) {
        Some(scaled) => scaled,
        None => return Err(ParseError::AmountOverflow(value.to_owned())),
    };

    let mut fractional: Amount = 0;
    for byte in fraction.bytes() {
        fractional = match fractional
            .checked_mul(10)
            .and_then(|next| next.checked_add(u64::from(byte - b'0')))
        {
            Some(next) => next,
            None => return Err(ParseError::AmountOverflow(value.to_owned())),
        };
    }
    // Pad the fraction to exactly four digits, e.g. ".5" becomes 5000.
    for _ in fraction.len()..4 {
        fractional = match fractional.checked_mul(10) {
            Some(fractional) => fractional,
            None => return Err(ParseError::AmountOverflow(value.to_owned())),
        };
    }

    scaled = match scaled.checked_add(fractional) {
        Some(scaled) => scaled,
        None => return Err(ParseError::AmountOverflow(value.to_owned())),
    };

    if scaled == 0 {
        return Err(ParseError::ZeroAmount);
    }

    if negative {
        return Err(ParseError::NegativeAmount(value.to_owned()));
    }

    Ok(scaled)
}

fn format_amount(amount: Amount) -> String {
    let whole = amount / 10_000;
    let fraction = amount % 10_000;

    if fraction == 0 {
        return whole.to_string();
    }

    let mut text = format!("{whole}.{fraction:04}");
    // The fraction is nonzero, so trimming zeros never reaches the dot.
    let end = text.trim_end_matches('0').len();
    text.truncate(end);

    text
}

fn balance_row(client: ClientId, account: &Account) -> BalanceRow {
    // The invariant total >= held makes this exact; output must not fail.
    let available = account.total.saturating_sub(account.held);

    BalanceRow {
        client,
        available: format_amount(available),
        held: format_amount(account.held),
        total: format_amount(account.total),
        locked: account.locked,
    }
}

#[cfg(test)]
mod tests;
