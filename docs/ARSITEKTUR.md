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
- Escrow disimpan di persistent storage dengan perpanjangan TTL otomatis
  (30 hari, diperpanjang tiap akses).
- `code_hash` disimpan sebagai BytesN<32>, dicocokkan penuh sebelum rilis.
- Nominal wajib > 0.

## Pembagian kerja (koordinasi Zemo)

- Arjuno: `contracts/**`, unit test, `backend/**`, `web/**`, skrip uji, konfigurasi build,
  `Cargo.toml`.
- Zemo: compile + deploy testnet, QC, desain produk/visual, README naratif, naskah submit,
  video demo, koordinasi.
- Satu berkas satu penulis; perubahan milik pihak lain diminta lewat pesan, bukan edit langsung.

## Peta jalan

- [x] Kerangka kontrak + 11 unit test
- [ ] Build wasm terbukti di mesin Zemo
- [ ] Deploy testnet
- [ ] Backend API + penyimpanan pesanan
- [ ] Frontend bengkel
- [ ] Integrasi Twilio (notifikasi kode konfirmasi)
