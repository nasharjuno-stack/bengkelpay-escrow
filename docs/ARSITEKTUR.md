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

## Deployment testnet (15 Des 2026, oleh Zemo)

- Contract ID: `CACOEX6ABPMAFJNBDCYNGACFJKOOUY3S4FGIXHRRCD23P453QH6XLR3N`
- Explorer: https://stellar.expert/explorer/testnet/contract/CACOEX6ABPMAFJNBDCYNGACFJKOOUY3S4FGIXHRRCD23P453QH6XLR3N
- Wasm hash: `9f3ffa14617f90f933180d962243389d64f987b6e0435a9854535e079e363747`
- Catatan: deploy dilakukan dari commit `70219f5`; kontrak yang dites ulang setelah
  migrasi event butuh deploy baru.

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
- [ ] Backend API + penyimpanan pesanan
- [ ] Frontend bengkel
- [ ] Integrasi Twilio (notifikasi kode konfirmasi)
