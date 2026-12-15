# BengkelPay Escrow

Escrow payments for motorcycle workshops, built on Stellar (Soroban).

A customer's payment stays locked in a smart contract until the workshop finishes
the job. The money is released when the customer confirms, when the workshop
presents the customer's completion code, or when an arbiter settles a dispute.
If the workshop misses the deadline, the customer can claim the money back.

**Live demo (static):** https://nasharjuno-stack.github.io/bengkelpay-escrow/

**Demo video (129 s):** https://drive.google.com/open?id=1JdGFRy0UXeDaW3si59wd5y4yqoOzCSbU

**Contract on Stellar testnet:**
`CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB`
([explorer](https://stellar.expert/explorer/testnet/contract/CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB))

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

## What's built

- **Soroban contract** (`contracts/escrow/`) — the escrow logic above, with
  `#[contractevent]` events (`Created`, `Funded`, `Released`, `Refunded`,
  `Disputed`, `Resolved`, `Cancelled`). Deployed on testnet (below).
- **Backend API** (`backend/app.py`) — a dependency-free Python (stdlib) JSON
  service over SQLite. It stores order metadata for the workshop UI and serves
  the web interface; the contract remains the source of truth for money.
  Endpoints: `GET /api/health`, `GET /api/config`, `GET|POST /api/orders`,
  `GET /api/orders/<id>`, `PATCH /api/orders/<id>/status` (status transitions
  are guarded). Party addresses are fully validated, including the StrKey
  checksum.
- **Web dashboard** (`web/`) — a single-page workshop/customer interface with
  no framework: order form, order list, KPIs, contract card, and an on-chain
  panel. With the Freighter wallet connected on testnet, the page can create
  an escrow on-chain, read an escrow back from the contract via Soroban RPC,
  and fund it. Amounts are parsed as exact decimal strings into stroops with
  `BigInt` (no floats, max 7 decimals, i128 bound enforced).
- **Static demo copy** (`docs/`) — the same web assets with relative paths,
  published via GitHub Pages.

## Live demo and its honest limits

Demo: https://nasharjuno-stack.github.io/bengkelpay-escrow/

GitHub Pages serves static files only, so the backend API does not run there:
the order list, order form, and KPI cards have no data on the public demo.
Known limitation at the current commit: the page loads the contract ID from
the backend's `/api/config` and has no static fallback yet, so the on-chain
panel is also blocked on Pages until that fallback is added. The full flow —
orders plus on-chain create/read/fund — works when run locally as below.
The contract itself is live on testnet and can be inspected in the explorer
regardless of the demo page.

## Run it locally

Requirements: Python 3. No third-party packages needed for the backend or web.

```bash
python3 backend/app.py
# BengkelPay service on http://127.0.0.1:8000
```

Then open http://127.0.0.1:8000 — the backend serves both the API and the web
dashboard. Optional environment variables: `PORT` (default `8000`),
`BENGKELPAY_DB` (SQLite path), `BENGKELPAY_CONTRACT` (contract ID override).

To try the on-chain panel, install the Freighter browser extension, switch it
to **TESTNET**, fund the account from the testnet friendbot, then connect the
wallet on the page to create, read, and fund escrows against the testnet
contract. No real funds are involved.

The wallet bundle (`web/vendor/wallet.js`, Soroban SDK + Freighter API) is
prebuilt and committed. To rebuild it after changing `web/src/wallet-entry.js`:

```bash
cd web && npm install && npm run build:wallet
```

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

## Live on Stellar testnet

- Contract ID: `CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB`
- Explorer: https://stellar.expert/explorer/testnet/contract/CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB
- Wasm hash: `b7a9e7da568ad79dd5e1b4476d80670cca5b13b5e5f66114c6e8003ab2bd56ee`

This is a testnet deployment for the Stellar Hacks: Full Orbit hackathon.
No real funds are involved.

## Build and test

Requirements for the contract: Rust with the `wasm32v1-none` target and the
Stellar CLI.

```bash
cargo test --workspace        # 18 contract unit tests
python3 backend/test_app.py   # 15 backend HTTP tests
stellar contract build        # produces target/wasm32v1-none/release/escrow.wasm
```

Deploy your own instance to testnet:

```bash
stellar contract deploy \
  --wasm target/wasm32v1-none/release/escrow.wasm \
  --source <your-testnet-account> \
  --network testnet
```

CI (`.github/workflows/ci.yml`) runs the contract tests, the backend tests,
and the contract build on every push.

## Repository structure

- `contracts/escrow/` — Soroban escrow contract and unit tests
- `backend/` — Python stdlib API service and HTTP tests
- `web/` — workshop/customer web dashboard and Freighter wallet integration
- `docs/` — static copy of the web demo for GitHub Pages, plus
  `docs/ARSITEKTUR.md` (architecture and deployment notes, Indonesian)

## Status

Built for **Stellar Hacks: Full Orbit** (December 2026). The contract, backend,
and web dashboard are complete and tested (18 contract tests, 15 backend
tests), and the contract is deployed on testnet. This is hackathon software:
not yet audited and not for mainnet use with real funds.

## License

MIT — see `LICENSE`.
