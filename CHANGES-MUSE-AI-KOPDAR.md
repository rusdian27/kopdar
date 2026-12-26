# Perubahan Muse AI Kopdar

Muse AI Kopdar adalah fork bersih dari multi-agent-account-manager karya ldjx7,
tag v0.9.0, berlisensi Apache License 2.0. Berkas LICENSE dan atribusi penulis
asli dipertahankan. Perubahan dibuat 17 Desember 2026 sesuai rencana audit dan
pembersihan pemilik.

## Dibuang atau dimatikan

- Relay dan server penulis: alamat relay resmi dan server resmi dikosongkan
  permanen, suntikan secret build penulis dibuang, workflow rilis penulis dan
  overlay Pro tertutup dibuang.
- Komunitas dan sponsor penulis: community.json, QR komunitas, gambar sponsor,
  tautan Telegram, QQ, dan diskusi GitHub penulis.
- Pool proxy dan sing-box: modul diganti stub proxy_stub, unduhan binair saat
  build dibuang, mobile-sing-box dibuang, tugas Gradle pembangun binair proxy
  di plugin Android dibuang.
- Impor dan salin cookie: perintah copy_account_cookie, import_account_cookies,
  dan import_cue_token_or_cookies selalu menolak. Login hanya lewat halaman
  resmi di WebView terisolasi per akun.
- Computer Use, server MCP lokal, jembatan ekstensi browser, ekstensi browser,
  kanal WeChat dan QQ: modul diganti stub aman, folder ekstensi dibuang.
- Update otomatis penulis: pemeriksaan update selalu membalas tidak ada update,
  unduhan update menolak, frontend tidak lagi memeriksa update berkala.
- Adapter situs jarak jauh dari server penulis: hanya adapter lokal.
- Kait ekstensi Pro dan kendali jarak jauh: stub selalu menolak.

## Dipertahankan

- Isolasi sesi WebView per akun, daftar akun, pindah cepat, indikator kuota.
- Protokol langsung Muse dan Hark, chat grup antar akun.
- Sinkron terenkripsi LAN dan WebDAV pilihan pengguna, server sinkron sendiri.
- Enkripsi bundle sinkron AES-256-GCM PBKDF2 120.000 iterasi.

## Identitas baru

- Nama aplikasi Muse AI Kopdar, identifier com.museaikopdar.app, versi 0.1.0.
- Namespace plugin Android com.museaikopdar.app.session.

## Penggantian nama, 26 Desember 2026

- Seluruh nama aplikasi asal di teks, kode, dan konfigurasi diganti menjadi Kopdar.
- Paket Android lama yang tidak dipakai dihapus. Aturan ProGuard diarahkan ke com.museaikopdar.app.
- Hak cipta dan lisensi Apache 2.0 milik penulis asli tetap dipertahankan di berkas LICENSE.

## Versi 1.0.0, 26 Desember 2026

- Tampilan ponsel baru di folder `mobile/`. APK tidak lagi membawa tampilan desktop.
- Galeri hasil, pencarian di semua chat, topik grup, otomasi terjadwal, nada notifikasi, dan pembaruan dari GitHub Releases.
- Layanan latar belakang Android, alarm tepat waktu, dan penerima boot untuk otomasi (`KopdarPonsel.kt`).
- Persetujuan otomatis kini mengenali kata hapus, bayar, keluar akun, dan sejenisnya dalam bahasa Indonesia dan Jepang.
- Teks sistem Android tersedia dalam bahasa Indonesia. Prompt bawaan diganti dengan prompt berbahasa Indonesia.
- Ikon dan logo baru.
- Nama paket diganti dari `com.museaikopdar.app` menjadi `com.kopdar.app`, dan nama aplikasi menjadi Kopdar.
