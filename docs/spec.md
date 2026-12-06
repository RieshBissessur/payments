# Spec — Payments Processor

Consolidated functional spec derived from `design.md`, `assumptions.md`, `decisions.md`
and the test fixtures in `tests/data/`. Clarified points are marked **[clarified]**.

## 1. Overview

A single-pass, streaming CSV processor. Each row is a transaction against a client
account. Successfully applied transactions mutate in-memory balances; every
rejected row is skipped with a reason logged to stderr. After the input is
exhausted, client balances are written as CSV to stdout.

## 2. CLI contract **[clarified]**

- Input: file path in `argv[1]`. Read failures (missing file, unreadable, I/O
  error mid-stream) are fatal: exit 1. Bad usage (missing or extra arguments)
  exits 2 with a usage line.
- Output: balances CSV on stdout.
- Rejected rows are **not** fatal; processing continues.

## 3. Value domains

| Value | Representation | Constraint |
|---|---|---|
| Money | `u64` counts of 1/10,000 (fixed point, scale 4), non-negative by construction | Input amounts must be positive; negative rows rejected at parse. A negative balance is unrepresentable. |
| Client ID | `u16` | values > 65535 are invalid (`invalid_client_overflow`) |
| Transaction ID | `u32`, global namespace, unique per **successfully applied** transaction | uniqueness is across all clients and types (`invalid_duplicate_tx_id`); values beyond `u32` are invalid |

## 4. Input format

Header: `type,client,tx,amount`. Dispute-class rows have no amount:

```
type,client,tx,amount
deposit,1,1,1.0
dispute,1,1
```

### Row parsing and validation (reject → skip with reason)

1. **Header detection** — **[clarified]**: the header is optional and matched
   case-insensitively. Only the
   **first row** is examined: if its trimmed fields are exactly
   `type,client,tx,amount` (whitespace tolerated around fields) it is
   stripped; otherwise it is processed as a transaction like every other row.
   A first row that lists all four column names **in the wrong order** fails
   the whole import ("input header columns are out of order") — positional
   field parsing would otherwise silently misassign every row.
   An input without a header is fully processed (`format_no_header`).
   Blank lines are skipped (`format_blank_lines_skipped`).
2. **Field count** — deposit/withdrawal rows: exactly 4 fields. Dispute/
   resolve/chargeback rows: 3 or 4 fields — **[clarified]** these types need no
   amount, so only `type`, `client` and `tx` are parsed; any value in the
   amount column (missing, zero or nonzero) is never parsed or validated and is
   ignored (`format_dispute_amount_ignored`). A 5th field on any row, or fewer
   than 3 fields, is malformed.
3. **Type** — one of `deposit`, `withdrawal`, `dispute`, `resolve`, `chargeback`
   (`invalid_unknown_type`), matched case-insensitively.
4. **IDs** — client and tx must parse; client must fit `u16`
   (`invalid_ids_not_numeric`).
5. **Amount** (deposits/withdrawals only) — must parse as decimal; at most 4
   decimal places (`invalid_amount_precision`); strictly positive, so zero and
   negative amounts are invalid — a zero transaction signifies an issue with
   the transaction **[clarified]** (`invalid_amount_negative`,
   `invalid_zero_amount`). The parsed value must not overflow the u64 1/10,000
   representation.

Whitespace padding around fields is tolerated (`format_whitespace_padding`).
Amounts with trailing zeros on input are fine (`1.5000`, `2`).

## 5. State model

Per client (`BTreeMap<u16, Account>` for deterministic output ordering):

| Field | Meaning |
|---|---|
| `total` | lifetime net funds (u64, 1/10,000ths) |
| `held` | sum of amounts under active dispute |
| `locked` | true after a chargeback; permanent for the run |

Invariant after every applied transaction:
`available = total − held ≥ 0` and `total ≥ 0`. `available` is never stored.

Transaction history: in-memory map of applied deposits/withdrawals only,
`tx_id → (client, kind, amount, disputed)`. Disputes, resolves and chargebacks
are not ledgered (`decisions.md`). The tx ID is claimed **only on success**, so a
failed or malformed row may be retried later with the same ID and corrected
details (`assumptions.md`).

Transaction ID consumption — **[clarified]**:

- A **permanent seen-set** records every tx ID that has ever been successfully
  processed. It is independent of the deposit/withdrawal history: a chargeback
  removes the history entry, but the ID stays in the seen-set and can **never**
  be reused (`order_tx_id_permanent_after_chargeback`).
- The seen-set is consulted **after** full row validation. A validated
  deposit/withdrawal whose ID is already consumed is skipped as an **idempotent
  replay** — no state change, logged with a `duplicate` reason — regardless of
  whether the resent details match the original (`order_idempotent_resent`).
  Malformed resends are not recognised as replays and are rejected with the
  malformed reason instead.
- Only deposit/withdrawal rows claim IDs. Dispute-class rows reference an
  existing ID and are never subject to the seen-set check; their idempotency
  comes from the state machine (dispute twice / resolve twice are no-ops).

## 6. Transaction semantics

All preconditions are checked against current state; any unmet precondition or
arithmetic overflow or underflow **[clarified]** skips the row (balances
untouched).

| Type | Precondition | Effect on success |
|---|---|---|
| `deposit` | account not locked; amount > 0 | Creates account if absent (`total = amount`). Otherwise `total += amount`. Records tx in history. |
| `withdrawal` | account exists; not locked; **`available ≥ amount`** — held funds are protected **[clarified]** | `total -= amount`. Records tx in history. |
| `dispute` | target tx exists in history for **this** client; not already disputed; account not locked | `held += amount` (total unchanged); tx marked `disputed`. Multiple concurrent disputes are allowed and held accumulates (`apply_multiple_disputes_held_accumulates`). |
| `resolve` | target tx is currently disputed; account not locked | `held -= amount` (total unchanged); tx `disputed = false`. Tx stays in history and can be disputed again (`apply_dispute_resolve_cycle`, `apply_mixed_end_to_end`). |
| `chargeback` | target tx is currently disputed; account not locked | Deposit: `total -= amount`. Withdrawal: `total += amount`. Either way `held -= amount`. Tx is **removed** from history. Account becomes `locked`. |

**Sufficiency check** — **[clarified]**: a `withdrawal` must satisfy
`available = total − held ≥ amount` before applying; the check collapses into
the subtraction itself, requiring the remainder to still cover `held`.
A chargeback of a deposit performs no sufficiency check: it reduces `total`
and `held` by the same amount, so `available` is unchanged, and the
subtractions cannot underflow while the invariants hold
(`total ≥ held`, and `held ≥ amount` for any disputed entry). Amounts are
unsigned, so a negative `available` or `total` is unrepresentable: any
subtraction that would go below zero is rejected by the checked arithmetic
and skips the row.

Explicitly rejected orderings (all fixture-pinned):

- `dispute`/`resolve`/`chargeback` referencing an unknown tx, another client's
  tx, or a tx not yet seen (`order_dispute_before_deposit` — the same tx ID may
  later be used by a deposit).
- `dispute` twice on one tx (`order_dispute_twice`); `resolve` twice
  (`order_resolve_twice`); `resolve` after chargeback
  (`order_resolve_after_chargeback` — the chargeback already removed the tx
  from history, so the row reports `unknown_tx`, not `locked`);
  `chargeback` without a prior dispute
  (`order_chargeback_before_dispute` — account is *not* locked).
- Any transaction for a locked client is ignored — deposits, withdrawals and
  dispute-class rows alike (`apply_locked_ignores_new_transactions`). Other
  clients are unaffected. A chargeback while other txs are still disputed is
  allowed; remaining held amounts stay on the locked account. For dispute-class
  rows the reference check (unknown tx, wrong client) runs **before** the
  locked check, so a locked client referencing an unknown or foreign
  transaction reports that reason instead of `locked`.
- A validated resend of a consumed tx ID is an idempotent no-op
  (`order_idempotent_resent`); the ID is never freed, not even by a chargeback
  (`order_tx_id_permanent_after_chargeback`).
- A withdrawal for an unknown client does **not** create the account
  (`invalid_withdrawal_no_account`); accounts are created only by deposits.
- A failed withdrawal does not consume its tx ID
  (`invalid_withdrawal_insufficient_funds` — a later smaller withdrawal with a
  new ID applies).

Note: unlike the classic version of this problem, both deposits **and**
withdrawals can be disputed and charged back (`assumptions.md`,
`apply_chargeback_withdrawal_returns_funds`).

## 7. Skip reporting **[clarified]**

Every rejected row is written to stderr with a mapped failure reason via a small
hand-rolled error logger (no `tracing`/`log` dependency). Reasons include:
field count, unknown type, non-numeric ID, client overflow, amount not numeric,
amount precision, amount negative or zero, duplicate tx ID — idempotent replay
(validated rows only), unknown client, insufficient available funds,
unknown/disputed state violations for dispute-class rows, locked account,
arithmetic overflow. stdout stays clean: only the final balances CSV.

## 8. Output format

```
client,available,held,total,locked
1,1.5,0,1.5,false
```

- Rows sorted by client ID ascending (B-Tree ordering, no sort needed).
- Money printed as decimal with trailing zeros trimmed: `3.5`, `2.1`, `2` —
  never `3.5000` (`format_amount_canonical_output`).
- `locked` printed as `true`/`false`.
- Header always printed, even for empty input (`format_header_only`).
- Values are `u64` and never negative: the type makes a negative balance
  unrepresentable (`format_amount_canonical_output`).

## 9. End-to-end invariant

For every applied transaction the assertions hold:

1. `total − held ≥ 0` and `total ≥ 0` — guaranteed by the unsigned `u64`
   amount type; checked arithmetic rejects any operation that would underflow.
2. Every tx ID in the deposit/withdrawal history maps to exactly one existing
   deposit/withdrawal, and the history's ID set is a subset of the permanent
   seen-set (consumed IDs are a superset of history IDs).
3. `held` equals the sum of amounts of currently disputed txs in history.
4. A client is locked iff it has had ≥ 1 chargeback; locking is irreversible
   within the run.

## 10. Key flows

### 10.1 Row processing pipeline

```mermaid
flowchart TD
    A[Open input file] --> B[Read next row]
    B --> C{More rows?}
    C -->|no| W[Write balances CSV to stdout] --> X[Exit 0]
    C -->|yes| H{First row of file?}
    H -->|yes + matches header| S[Strip header row] --> B
    H -->|no| V[Parse and validate row<br/>field count, type, ids, amount]
    V -->|malformed| L[Log skip reason to stderr] --> B
    V -->|valid| D{Deposit / withdrawal with<br/>consumed tx ID?}
    D -->|yes| L2[Log idempotent replay to stderr] --> B
    D -->|no| P{Account preconditions met?}
    P -->|no| L3[Log state reason to stderr] --> B
    P -->|yes| F[Apply transaction<br/>claim tx ID on success] --> B
```

### 10.2 Deposit / withdrawal

```mermaid
flowchart TD
    T[deposit / withdrawal] --> L0{Account locked?}
    L0 -->|yes| SKIP[Skip: log reason]
    L0 -->|no| Q{Kind}
    Q -->|deposit| D{Account exists?}
    D -->|no| C1[Create account<br/>total = amount]
    D -->|yes| C2[total += amount]
    Q -->|withdrawal| W1{Account exists?}
    W1 -->|no| SKIP
    W1 -->|yes| W2{available = total - held<br/>>= amount?}
    W2 -->|no| SKIP
    W2 -->|yes| C3[total -= amount]
    C1 --> HIST[Claim tx ID<br/>record in history]
    C2 --> HIST
    C3 --> HIST
```

### 10.3 Dispute-class rows (dispute / resolve / chargeback)

All three kinds share one reference check — the target tx must exist in
history and belong to the row's client — and it runs **before** the locked
check.

```mermaid
flowchart TD
    R[dispute / resolve / chargeback] --> V{Tx exists in history<br/>and is owned by this client?}
    V -->|no| SKIP1[Skip: unknown_tx / wrong_client]
    V -->|yes| L0{Account locked?}
    L0 -->|yes| SKIP2[Skip: locked]
    L0 -->|no| S{Dispute state legal?}
    S -->|no| SKIP3[Skip: already_disputed / not_disputed]
    S -->|yes| K{Kind}
    K -->|dispute| D1{available >= amount?}
    D1 -->|no| SKIP4[Skip: insufficient_funds]
    D1 -->|yes| D2[held += amount<br/>disputed = true]
    K -->|resolve| R1[held -= amount<br/>disputed = false<br/>tx stays in history]
    K -->|chargeback| CB{Original kind}
    CB -->|deposit| CB2[total -= amount<br/>held -= amount]
    CB -->|withdrawal| CB3[total += amount<br/>held -= amount]
    CB2 --> RM[Remove tx from history<br/>account locked]
    CB3 --> RM
    D2 --> DONE[Continue stream]
    R1 --> DONE
    RM --> DONE
```

### 10.4 Transaction state machine

Reproduced from `design.md`; dispute-class rows are validated against this
machine (unknown tx, wrong client, or an illegal transition is a skip).

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Applied: deposit / withdrawal
    Applied --> Applied: deposit / withdrawal
    Applied --> Held: dispute
    Held --> Applied: resolve
    Held --> ChargedBack: chargeback
    ChargedBack --> [*]
```

### 10.5 Transaction ID lifecycle

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Unclaimed: tx id never seen
    Unclaimed --> Claimed: deposit / withdrawal applied
    Claimed --> Claimed: validated resend (idempotent no-op)
    Claimed --> Consumed: chargeback (history entry removed)
    note right of Consumed
        ID stays permanently consumed;
        never reusable, by any client
    end note
    Unclaimed --> Unclaimed: malformed / failed row (not claimed)
```

## 11. Out of scope

- No external database or persistence beyond the single run.
- No ledger of attempts or audit trail beyond stderr skip lines.
- No pagination/streaming resume; input is assumed to fit the machine's memory
  for account state and deposit/withdrawal history.
