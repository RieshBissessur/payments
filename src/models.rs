//! Shared transaction, account, and CSV row types.

use serde::Serialize;

/// Money amount in 1/10,000ths.
///
/// Unsigned: balances and parsed amounts are never negative, so an
/// underflowing subtraction is a rejected operation rather than a value.
pub type Amount = u64;

/// Client identifier.
pub type ClientId = u16;

/// Global transaction identifier.
pub type TransactionId = u32;

/// Transaction kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransactionKind {
    /// Deposit funds.
    Deposit,
    /// Withdraw funds.
    Withdrawal,
    /// Hold funds from an applied transaction.
    Dispute,
    /// Release held funds.
    Resolve,
    /// Reverse a disputed transaction and lock the account.
    Chargeback,
}

/// Kind of entry recorded in deposit/withdrawal history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LedgerKind {
    /// Deposit entry.
    Deposit,
    /// Withdrawal entry.
    Withdrawal,
}

/// A validated transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    /// Transaction kind.
    pub kind: TransactionKind,
    /// Owning client.
    pub client: ClientId,
    /// Transaction identifier.
    pub tx_id: TransactionId,
    /// Amount for deposit/withdrawal rows.
    pub amount: Option<Amount>,
}

/// In-memory state for one client.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Account {
    /// Lifetime net funds.
    pub total: Amount,
    /// Funds under active dispute.
    pub held: Amount,
    /// Whether a chargeback locked the account.
    pub locked: bool,
}

/// An applied deposit or withdrawal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Owning client.
    pub client: ClientId,
    /// Deposit or withdrawal.
    pub kind: LedgerKind,
    /// Original amount.
    pub amount: Amount,
    /// Whether the entry is under dispute.
    pub disputed: bool,
}

/// One output row in the balances CSV.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BalanceRow {
    /// Client identifier.
    pub client: ClientId,
    /// Available funds.
    pub available: String,
    /// Held funds.
    pub held: String,
    /// Lifetime net funds.
    pub total: String,
    /// Whether the account is locked.
    pub locked: bool,
}

/// Errors from reading or writing CSVs.
#[derive(Debug)]
pub enum ImportError {
    /// Input file could not be opened.
    Open {
        /// Path that failed to open.
        path: String,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// Reading the input failed mid-stream.
    Read(csv::Error),
    /// Writing a record failed.
    Write(csv::Error),
    /// Flushing the output failed.
    Finish(std::io::Error),
    /// Input header listed the expected columns in the wrong order, so
    /// positional field parsing would silently misassign them.
    BadHeader {
        /// The header row as it appeared in the input.
        header: String,
    },
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open { path, source } => {
                write!(f, "could not open input file {path:?}: {source}")
            }
            Self::Read(_) => write!(f, "reading input failed"),
            Self::Write(_) | Self::Finish(_) => write!(f, "writing output failed"),
            Self::BadHeader { header } => write!(
                f,
                "input header columns are out of order: {header} (expected type,client,tx,amount)"
            ),
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Open { source, path: _ } => Some(source),
            Self::Read(err) => Some(err),
            Self::Write(err) => Some(err),
            Self::Finish(err) => Some(err),
            Self::BadHeader { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
