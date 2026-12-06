# Design

## High Level Design

- Stream entries from CSV one at a time and map to a transaction with validation.
- Apply: create a user entry for the client's first deposit; otherwise apply to the existing balance depending on the transaction type.
- User Balances store total, held and locked. available is never stored; it is always derived as available = total - held, and this must hold after every applied transaction.
- Amounts are unsigned 64-bit counts of 1/10,000ths (fixed point, scale 4), so arithmetic is exact and no precision is lost; balances are non-negative by construction and checked arithmetic rejects overflow or underflow.
- Successfully applied deposits and withdrawals are added to a history as well as an indicator if a transaction is being disputed.
- Unsuccessfully applied transactions are logged and ignored.
- Once all transactions are processed, user balances are written to a CSV.

## Input Format

type, client, tx, amount
deposit, 1, 1, 2.0
deposit, 2, 2, 2.0
dispute, 1, 1
resolve, 1, 1
withdrawal, 1, 3, 0.5
dispute, 2, 2
chargeback, 2, 2


## Output Format

client,available,held,total,locked
1,1.5,0,1.5,false
2,0,0,0,true


## Transactions 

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

- deposit
  - total += amount → available grows
  - entry created with total = amount if the client does not exist
- withdrawal
  - total -= amount → available shrinks
- dispute
  - removes the disputed amount from available → held
  - held += amount (total unchanged)
  - disputed = true
- resolve
  - releases the held amount back
  - held -= amount (total unchanged)
  - disputed = false
- chargeback
  - reverses the original transaction
    - deposit → total -= amount
    - withdrawal → total += amount; 
    - held -= amount either way
  - account locked
  - original tx removed
