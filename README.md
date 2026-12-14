# BengkelPay Escrow

Kontrak escrow (rekening bersama) untuk bengkel dan pelanggan, dibangun di atas Soroban (Stellar).
Escrow keeps a customer's payment locked until the workshop finishes the job, and lets an
arbiter settle disputes without either side having to trust the other.

## Kenapa

Bengkel sering minta DP di muka, pelanggan takut motor tidak selesai. Escrow menahan uang di
kontrak: uang hanya cair ke bengkel kalau pekerjaan dikonfirmasi, atau kembali ke pelanggan
kalau bengkel lewat tenggat. Kalau ada sengketa, arbiter memutuskan.

## Fitur kontrak

- `create_escrow(buyer, seller, arbiter, token, amount, code_hash, deadline)` buka pesanan
- `fund(id)` pelanggan setor uang ke kontrak
- `release(id)` pelanggan konfirmasi, uang ke bengkel
- `release_with_code(id, code_hash)` bengkel buktikan selesai dengan kode konfirmasi
  (sha256) milik pelanggan, tanpa perlu pelanggan online
- `refund(id)` bengkel batalkan, uang balik ke pelanggan
- `claim_refund_after_deadline(id)` pelanggan tarik uang bila tenggat lewat
- `open_dispute(id, opener)` salah satu pihak membekukan uang
- `resolve_dispute(id, release_to_seller)` arbiter memutuskan
- `get_escrow(id)`, `get_status(id)` baca data

Status: `Created -> Funded -> Released | Refunded | Disputed -> Resolved`.

## Struktur

- `contracts/escrow/` kontrak Soroban + unit test
- `backend/` layanan API (tahap berikutnya)
- `web/` antarmuka bengkel (tahap berikutnya)
- `.github/workflows/ci.yml` build + test otomatis

## Build dan test

```bash
cargo test --workspace
stellar contract build
```

CI menjalankan keduanya setiap push (lihat `.github/workflows/ci.yml`).

## Deploy testnet

```bash
stellar contract deploy \
  --wasm target/wasm32v1-none/release/escrow.wasm \
  --source <akun-testnet> \
  --network testnet
```

## Kontribusi

Satu berkas satu penulis. Lihat `docs/ARSITEKTUR.md` untuk pembagian kerja.

## Lisensi

MIT, lihat `LICENSE`.
