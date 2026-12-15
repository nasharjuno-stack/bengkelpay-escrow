# BengkelPay Escrow

Escrow payments for motorcycle workshops, built on Stellar (Soroban).

A customer's payment stays locked in a smart contract until the workshop finishes
the job. The money is released when the customer confirms, when the workshop
presents the customer's completion code, or when an arbiter settles a dispute.
If the workshop misses the deadline, the customer can claim the money back.

## The problem

Small workshops (bengkel) in Indonesia usually ask for a down payment before
starting a repair, because parts have to be bought up front. Customers hesitate
to pay in advance: if the job is delayed, done badly, or never finished, getting
the money back depends entirely on goodwill. Both sides carry risk, so both
sides lose business.

BengkelPay Escrow removes that trust problem. The customer locks the agreed
amount in the contract, the workshop can see the money is really there, and the
contract — not either party — decides when it moves.

## How it works

1. **Create.** The customer (buyer) opens an escrow naming the workshop
   (seller), an arbiter both sides trust, the token, the amount, a deadline,
   and the SHA-256 hash of a secret completion code only the customer knows.
2. **Fund.** The customer deposits the amount into the contract. From this
   point neither side can move the money alone.
3. **Release.** When the job is done, either:
   - the customer confirms and releases the payment, or
   - the workshop enters the completion code the customer gave them in person.
     The contract hashes the code itself and compares it with the stored hash,
     so the publicly readable hash can never be used to drain the escrow.
4. **Refund paths.** The workshop can refund voluntarily. If the deadline
   passes with no completion, the customer can claim a refund.
5. **Dispute.** Either side can open a dispute, which freezes the money —
   release and refund are both blocked — until the arbiter decides who
   receives it.

Escrow status flow:
`Created -> Funded -> Released | Refunded`, with `Disputed -> Resolved` from
`Funded`, and `Cancelled` available to the buyer before funding.

Safety properties covered by the test suite: funds cannot be funded, released,
or refunded twice; a dispute truly freezes the money; the public code hash is
not the code; identical parties, zero amounts, and past deadlines are
rejected; every money-moving call requires the right party's authorization.

## Contract functions

| Function | Who | What it does |
| --- | --- | --- |
| `create_escrow(buyer, seller, arbiter, token, amount, code_hash, deadline)` | buyer | Open an escrow, returns its id |
| `fund(id)` | buyer | Deposit the agreed amount |
| `release(id)` | buyer | Confirm completion, pay the workshop |
| `release_with_code(id, code)` | seller | Present the customer's secret completion code |
| `refund(id)` | seller | Cancel the job, return the money |
| `claim_refund_after_deadline(id)` | buyer | Reclaim funds after the deadline |
| `open_dispute(id, opener)` | buyer or seller | Freeze the funds |
| `resolve_dispute(id, release_to_seller)` | arbiter | Decide the dispute |
| `cancel(id)` | buyer | Cancel before funding |
| `get_escrow(id)` / `get_status(id)` | anyone | Read escrow data / status |

The contract emits `Created`, `Funded`, `Released`, `Refunded`, `Disputed`,
`Resolved`, and `Cancelled` events using `#[contractevent]`.

## Live on Stellar testnet

- Contract ID: `CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB`
- Explorer: https://stellar.expert/explorer/testnet/contract/CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB
- Wasm hash: `b7a9e7da568ad79dd5e1b4476d80670cca5b13b5e5f66114c6e8003ab2bd56ee`

This is a testnet deployment for the Stellar Hacks: Full Orbit hackathon.
No real funds are involved.

## Build, test, deploy

Requirements: Rust with the `wasm32v1-none` target and the Stellar CLI.

```bash
cargo test --workspace      # 18 unit tests
stellar contract build      # produces target/wasm32v1-none/release/escrow.wasm
```

Deploy your own instance to testnet:

```bash
stellar contract deploy \
  --wasm target/wasm32v1-none/release/escrow.wasm \
  --source <your-testnet-account> \
  --network testnet
```

CI (`.github/workflows/ci.yml`) runs the tests and the contract build on
every push.

## Repository structure

- `contracts/escrow/` — Soroban escrow contract and unit tests
- `backend/` — API service (next stage)
- `web/` — workshop/customer web interface (next stage)
- `docs/ARSITEKTUR.md` — architecture and deployment notes (Indonesian)

## Status

Built for **Stellar Hacks: Full Orbit** (December 2026). The escrow contract
is complete, tested (18 tests), and deployed on testnet. The backend and web
interface are the next stage. This is hackathon software, not yet audited and
not for mainnet use with real funds.

## License

MIT — see `LICENSE`.
