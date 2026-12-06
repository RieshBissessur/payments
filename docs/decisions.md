# Decisions

- Amounts will be represented and worked with in 10^4.
- Amounts and balances are stored as unsigned 64-bit values (`u64`, scale 4). Balances are never expected to be negative, so the type makes that invariant structural: a negative balance is unrepresentable. All arithmetic uses checked operations — a deposit that would exceed `u64::MAX`, or a withdrawal/resolve/chargeback that would subtract below zero, skips the row and leaves balances untouched. (Previously `i64`, where "never negative" was enforced only by convention and checked arithmetic.)
- We will use a B-Tree to store balances in-memory rather than an external db for the sake of solution simplicity as well as for consistent output ordering on event replay without sorting. Likewise deposits and withdrawal history will also be stored in an in-memory HashMap.
- Any issue with transactions data or applying a transaction will skip the transaction. This can be retried later with the same ID.
- Our transaction history is only for withdrawal and deposits to facilitate the chargeback flow rather than a ledger of attempts or all successfully processed transactions including disputes, resolves and chargebacks
- Zero amounts in a deposit or withdrawal are invalid and the row is skipped. A zero-value transaction signifies an issue with the transaction rather than a legitimate operation, so it is treated like other malformed rows.
- Transaction IDs are consumed permanently on success. A seen-set of successfully processed IDs is kept independent of the deposit/withdrawal history: a chargeback removes the history entry but the ID is never reusable. Validated resends of a consumed ID are idempotent no-ops; only fully validated rows are recognised as replays.
- Dispute-class rows (dispute/resolve/chargeback) parse only the fields they need (type, client, tx). Any amount column present is never parsed or validated and is ignored.
- Transaction kinds are matched case-insensitively, so `DEPOSIT` and `dIsPuTe` are valid input.
- The CSV header is optional and only recognised as the first row. If it matches the expected columns (case-insensitively, whitespace tolerated) it is stripped; a first row with all four column names in the wrong order fails the whole import rather than silently misassigning every field; otherwise every row, including the first, is processed as a transaction.
