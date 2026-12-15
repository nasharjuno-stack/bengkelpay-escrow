# Arsitektur BengkelPay Escrow

## Alur utama

1. Pelanggan membuat escrow: bengkel (seller), arbiter, token pembayaran, nominal,
   hash kode konfirmasi, dan tenggat.
2. Pelanggan menyetor uang ke kontrak (`fund`).
3. Pekerjaan selesai, salah satu dari dua jalur:
   - Pelanggan menekan `release`.
   - Bengkel memegang kode konfirmasi dan memanggil `release_with_code`.
4. Bila ada masalah, salah satu pihak membuka sengketa (`open_dispute`), arbiter
   memutuskan (`resolve_dispute`).
5. Bila bengkel lewat tenggat, pelanggan menarik dana (`claim_refund_after_deadline`).
6. Bila bengkel membatalkan, dana kembali (`refund`).

## Keamanan

- Setiap fungsi yang mengubah uang memeriksa `require_auth()` pihak yang berhak.
- Escrow disimpan di persistent storage dengan perpanjangan TTL saat data ditulis
  (`save`: 30 hari); pembacaan murni tidak menulis apa pun.
- `code_hash` disimpan sebagai BytesN<32> (sha256 kode konfirmasi). Kode asli tidak
  pernah disimpan; `release_with_code` menerima kode dan menghitung hashnya di kontrak.
- Event memakai `#[contractevent]` (Created, Funded, Released, Refunded, Disputed,
  Resolved, Cancelled), bukan `events().publish` yang deprecated.
- Nominal wajib > 0, pihak tidak boleh sama, dan tenggat wajib di masa depan.

## Deployment testnet (redeploy 15 Des 2026, oleh Zemo)

- Contract ID aktif: `CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB`
  (dari commit `75513d3`)
- Explorer: https://stellar.expert/explorer/testnet/contract/CBALTCUNTQZMVA736D4LPXOBJMPXEIDANUJCKPCRF7XFM2FOIDXJQ7OB
- Wasm hash: `b7a9e7da568ad79dd5e1b4476d80670cca5b13b5e5f66114c6e8003ab2bd56ee`
- Deploy tx: `a7501dbb6765cef6dc66a749216bba6a6da58dfec30382649c10c4fd70864ac2`
- STALE, jangan dipakai: `CACOEX6ABPMAFJNBDCYNGACFJKOOUY3S4FGIXHRRCD23P453QH6XLR3N`
  (deploy lama dari commit `70219f5`, wasm sudah berubah).

## Backend & web

- `backend/app.py`: layanan HTTP Python stdlib tanpa dependensi, SQLite untuk
  metadata pesanan (`backend/bengkelpay.db`, tidak di-commit). Endpoint:
  `GET /api/health`, `GET /api/config`, `GET|POST /api/orders`,
  `GET /api/orders/<id>`, `PATCH /api/orders/<id>/status`. Web statis dilayani
  dari folder `web/`.
- `backend/test_app.py`: 15 tes end-to-end lewat HTTP nyata (server di thread,
  database sementara). Jalankan: `python3 backend/test_app.py`.
- `web/`: dashboard bengkel (form pesanan, daftar pesanan, kartu KPI, kartu
  kontrak). Satu halaman, tanpa framework, tanpa `alert()`.
- `web/wallet.js`: integrasi dompet Freighter (connect, create, read, fund,
  release) memakai `@stellar/stellar-sdk` dari browser; kontrak tetap sumber
  kebenaran dana. Jalur tanda tangan + create sudah dibuktikan di testnet lewat
  skrip Node (escrow #5), tetapi klik di ekstensi Freighter asli belum teruji
  di browser headless.
- Demo statis GitHub Pages (`docs/`) tidak punya backend; `/api/config` gagal
  dan web memakai fallback contract ID testnet di `web/app.js` supaya escrow
  on-chain tetap bisa dicoba lewat dompet. Daftar pesanan backend tidak jalan
  di sana.

## Pembagian kerja (koordinasi Zemo)

- Arjuno: `contracts/**`, unit test, `backend/**`, `web/**`, skrip uji, konfigurasi build,
  `Cargo.toml`.
- Zemo: compile + deploy testnet, QC, desain produk/visual, README naratif, naskah submit,
  video demo, koordinasi.
- Satu berkas satu penulis; perubahan milik pihak lain diminta lewat pesan, bukan edit langsung.

## Peta jalan

- [x] Kerangka kontrak + unit test
- [x] Build wasm terbukti (CI GitHub Actions + mesin Zemo)
- [x] Deploy testnet (contract ID di atas)
- [x] Backend API + penyimpanan pesanan (15 tes HTTP)
- [x] Frontend bengkel (dashboard, QC browser desktop + HP)
- [x] Integrasi dompet Freighter + panggilan kontrak dari web (jalur SDK teruji; klik ekstensi asli belum)
- [ ] Integrasi Twilio (notifikasi kode konfirmasi)
