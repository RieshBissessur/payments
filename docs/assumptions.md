# Assumptions

- Transaction IDs can only be used once for a successful transaction of any type.
- Transaction IDs can be resent with correct details. A malformed or failure to process a transaction can be retried with corrected details.
- Deposits and withdrawals can be disputed.
- Valid client IDs fit in a u16
- Transaction amounts will only be at most 4 decimals
- Clients cannot have negative balances
- A negative amount in a transaction is invalid
