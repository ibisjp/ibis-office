<p align="center"><b>Indonesia</b> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>Suite perkantoran generasi berikutnya, dibangun dengan Rust dan GPU, yang membuka dokumen Anda persis seperti yang ditampilkan Microsoft Office.</b><br>
  Word (.docx), Excel (.xlsx) dan PowerPoint (.pptx) — cepat, akurat, di mana saja.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="Dokumen Word, Excel dan PowerPoint dibuka di ibisOffice" width="100%">
</p>

## Apa itu ibisOffice?

ibisOffice adalah suite perkantoran untuk melihat, menyunting, dan menyimpan dokumen Word, Excel, dan PowerPoint. Seluruhnya ditulis dengan Rust dan semua elemen digambar di GPU. Basis kode tunggal yang sama berjalan sebagai aplikasi desktop di macOS, Windows, dan Linux, serta di peramban web.

Tujuan kami sederhana: dokumen yang dibuat di Microsoft Office harus tampil sama saat dibuka di ibisOffice. Pemisahan baris, pemisahan halaman, garis tepi tabel, bahkan tanda skala pada bagan — kami membangun setiap bagian agar menghasilkan hasil yang sama dengan Office.

## Memulai

### Unduh aplikasi desktop

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Unduh untuk Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64-bit)</small><br>
      <small>ARM64: lihat tautan di bawah</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Unduh untuk Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 atau yang lebih baru (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Unduh untuk Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: unduh dan ekstrak `ibisOffice-0.8.14-Windows.zip`, lalu jalankan `ibisOffice.exe` di dalam folder `ibisOffice`. Pada PC Windows on ARM (Snapdragon dan lainnya), gunakan [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip) dengan cara yang sama.
- **macOS**: unduh dan ekstrak `ibisOffice-0.8.14-macOS.zip`, lalu pindahkan `ibisOffice.app` ke folder Applications.
- **Linux**: unduh `ibisOffice-0.8.14-Linux.AppImage`, izinkan agar bisa dijalankan sebagai program (`chmod +x`), lalu klik dua kali. Berjalan di distribusi Linux desktop utama (glibc 2.31 atau yang lebih baru: Ubuntu, Debian, Fedora, Arch Linux, dan lainnya). Tidak perlu instalasi maupun FUSE.
  Di NixOS, lihat [ibisOffice on NixOS](nixos.md) (dalam bahasa Inggris).
- **Coba versi web**: buka [playground](https://ibisjp.github.io/ibis-office/) di peramban Anda — tanpa instalasi (peramban dengan WebGPU). Buka contoh dokumen Word, Excel, dan PowerPoint dan langsung coba.
- **Catatan rilis**: lihat [CHANGELOG.md](../CHANGELOG.md) untuk catatan rilis dan pembaruan terbaru.
- **Tonton videonya**: pengenalan ibisOffice (YouTube).

  [![Video pengenalan ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Antarmuka baris perintah**: untuk konversi batch tanpa antarmuka ke PDF/PNG, pengaturan cetak, dan pengujian kinerja, lihat [Opsi Baris Perintah](cli-options.md) (dalam bahasa Inggris).
- **MCP**: kendalikan ibisOffice dari alat AI seperti ChatGPT, Claude Code, Codex, Antigravity, dan Visual Studio Code. Untuk pengaturannya, lihat [MCP](mcp.md) (dalam bahasa Inggris).
- **Menyematkan versi peramban**: letakkan di server web Anda sendiri dan buka dokumen dari sistem Anda, dengan tombol Close dan Download opsional yang mengirimkan event ke halaman Anda; lihat [Menyematkan versi peramban](web-embedding.md) (dalam bahasa Inggris).

## Tujuan

ibisOffice bertujuan menjadi suite perkantoran open source kelas dunia.

- **Kecepatan dan ketangguhan**: kode Rust yang aman terhadap memori, membuka dokumen besar dengan cepat, dan tidak mudah crash.
- **Tampilan sama dengan Microsoft Office**: posisi teks, pemisahan baris, pemisahan halaman, tabel, bagan, dan bentuk digambar persis seperti Office menggambarnya.
- **Tetap berupa file Microsoft Office**: buka dan simpan, lalu buka kembali di Office — tidak ada isi atau tata letak yang hilang.
- **Semua OS**: aplikasi desktop bekerja dan tampil sama di macOS, Windows, dan Linux.
- **Kecepatan native di peramban**: dengan WebAssembly dan WebGPU, tanpa perlu instalasi.
- **Kolaborasi real-time**: dengan edisi server, beberapa orang dapat menyunting dokumen yang sama secara bersamaan.

## Fitur

### Tiga format, satu aplikasi

- **Dokumen (.docx)**: paragraf dan gaya, poin dan penomoran, tabel, kolom, teks vertikal, ruby dan tipografi Asia Timur, catatan kaki dan catatan akhir, header dan footer, field (nomor halaman, daftar isi, indeks, referensi silang), persamaan (OMML, LaTeX, UnicodeMath), bentuk, gambar, bagan, SmartArt, anotasi tinta, perubahan dan komentar yang dilacak, surat massal, kontrol konten, proteksi dokumen, serta konversi format (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Spreadsheet (.xlsx)**: lebih dari 500 fungsi lembar kerja, array dinamis dan spill, `LET` dan `LAMBDA`, referensi terstruktur dan 3D, pemformatan bersyarat (bilah data, skala warna, kumpulan ikon), format angka (termasuk era Jepang dan format kustom), teks kaya dan panduan fonetik (furigana) di dalam sel, AutoFilter, pengurutan multi-kolom, tabel, PivotTable dan PivotChart, slicer dan timeline, bagan 2D/3D dan bagan Office 2016+ (Waterfall, Treemap, Sunburst, Histogram, Pareto, Box & Whisker, Funnel), sparkline, kontrol formulir, anotasi tinta, validasi data, Flash Fill, konsolidasi, subtotal, What-If Analysis (Goal Seek, Data Table, Scenario Manager, Forecast Sheet, Solver), tabel data Power Query, komentar dan catatan berulir, proteksi lembar dan buku kerja, serta konversi format (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Presentasi (.pptx)**: slide master, tata letak, tema dan varian, ukuran slide kustom, bagian, header dan footer, catatan pembicara dan handout; bentuk (seluruh 187 geometri preset ECMA-376, operasi penggabungan boolean, pengeditan titik, rotasi 3D, bevel dan ekstrusi), WordArt dan efek teks, persamaan, tabel, bagan, SmartArt, gambar (potong ke bentuk, efek artistik, hapus latar belakang), model 3D, video dan audio (potong, fade, bookmark, teks tertutup), anotasi tinta, tombol aksi dan tautan zoom; animasi (masuk, penekanan, keluar, jalur gerak, pemicu, langkah build bagan/SmartArt), transisi slide (termasuk Morph dan efek suara), pertunjukan slide dan Presenter View (dua layar, teleprompter, laser dan anotasi pena), pertunjukan kustom, pratinjau latihan dan rekaman, komentar, perbandingan presentasi, pemeriksa aksesibilitas, enkripsi kata sandi, serta konversi/ekspor format (.ppt, .odp, .ppsx, .potx, .pdf, .png, .gif animasi).
- **File berisi makro** (.docm, .xlsm, .pptm) juga dapat dibuka dan disimpan. Di Windows, macOS, dan Linux, makro VBA dalam buku kerja dapat dijalankan, diedit, dan di-debug setelah Anda menekan **Aktifkan Makro**; sebelum itu tidak ada yang dijalankan. Fitur ini bersifat eksperimental. Makro dalam dokumen dan presentasi, serta semua makro di browser dan di ponsel, dipertahankan apa adanya dan tidak dijalankan.

### Kompatibilitas, diukur — bukan ditebak

Kami memverifikasi kompatibilitas visual dengan pengukuran. Untuk setiap fitur, kami membuat dokumen uji dan membandingkan, piksel demi piksel, PDF yang dihasilkan Word, Excel, dan PowerPoint asli dengan yang digambar ibisOffice. File yang disimpan oleh ibisOffice diperiksa agar dapat dibuka di Office tanpa perbaikan.

### Layar cepat, digambar di GPU

Layar digambar di GPU (Metal di macOS, DirectX di Windows, Vulkan di Linux, WebGPU di peramban), sehingga pengguliran, pembesaran, dan perpindahan lembar terasa mulus. Antarmuka dibangun dengan GPUI, kerangka UI yang dibuat untuk editor berkinerja tinggi Zed.

### Desktop dan peramban

Kode Rust yang sama berjalan sebagai aplikasi native dan, sebagai WebAssembly, di dalam peramban.

## Keunggulan

- **Implementasi baru yang ditulis dari nol dengan Rust**: tidak ada kode warisan dari suite perkantoran lama. Aman terhadap memori, paralel, dan cepat.
- **Kompatibilitas rendering yang dijamin oleh proses**: lebih dari 70.000 pengujian terus-menerus membandingkan keluaran ibisOffice dengan Office, piksel demi piksel.
- **Setiap suntingan adalah sebuah "perintah"**: setiap perubahan melalui perintah yang hanya berisi ID dan nilai akhir. Ini adalah satuan untuk urungkan dan ulangi, serta satuan yang dipertukarkan dengan server dalam penyuntingan kolaboratif.
- **Setia pada standar**: file dibaca dan ditulis mengikuti standar internasional Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). Definisi bawaan seperti garis tepi bentuk menggunakan data resmi ECMA-376 yang didistribusikan oleh Ecma, tanpa perubahan.
- **AI-native, dengan MCP**: `ibisOffice --mcp` (di Windows, `ibisOffice-mcp.exe`) menjalankan ibisOffice sebagai server MCP (Model Context Protocol) (lihat [Menggunakan ibisOffice dari asisten AI](mcp.md), dalam bahasa Inggris). Asisten AI seperti Claude dapat membuka file Word, Excel, dan PowerPoint, membaca dan menyunting teks, sel, tabel, dan slide di dalamnya, membatalkan suntingan, serta menyimpan atau mengekspornya. Hanya folder yang Anda izinkan yang dapat diakses.
- **Hanya komponen yang aman untuk penggunaan komersial**: setiap pustaka yang kami gunakan berada di bawah lisensi yang mengizinkan penggunaan komersial, seperti Apache-2.0, MIT, atau BSD. Tidak ada pustaka copyleft yang digunakan (diperiksa pada setiap perubahan dengan `cargo deny`).

## Latar belakang

Kami menyediakan ibisStorage, layanan penyimpanan dan berbagi file seperti Google Drive. Layanan ini perlu menampilkan pratinjau dan menyunting file Office secara daring — cepat, akurat, dan tanpa membebani server. Itulah alasan kami membangun ibisOffice.

## Kecepatan

Semakin kecil semakin cepat. Angka di dalam tanda kurung menunjukkan berapa kali lebih lama setiap produk dibandingkan ibisOffice.

### Dari membuka file hingga layar pertama

Dengan aplikasi yang sudah berjalan, waktu dari saat Anda meminta aplikasi membuka file hingga halaman pertama (slide pertama untuk pptx, layar pertama dari lembar pertama untuk xlsx) tampil sepenuhnya.

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| File | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Presentasi (.pptx)<br>31 slide, 35,9 MB | **0,59 s** | 2,16 s (3,7×) | 4,40 s (7,5×) | 4,75 s (8,1×) |
| Dokumen (.docx)<br>140–154 halaman dalam bahasa Inggris, 0,12 MB | **0,45 s** | 1,11 s (2,5×) | 1,70 s (3,8×) | 3,15 s (7,0×) |
| Spreadsheet (.xlsx)<br>22 lembar, 29 bagan, 589.000 formula, 13,7 MB | **0,52 s** | 14,07 s (27,0×) | 6,82 s (13,1×) | 9,36 s (17,9×) |

Kami merekam jendela aplikasi (hingga 60 frame per detik) dan mengukur dari video waktu sejak permintaan membuka hingga layar berhenti berubah. Frame terakhir diperiksa secara visual.

### CSV 1.000.000 baris: waktu hingga tampilan pertama

Dengan aplikasi yang sudah berjalan, waktu dari saat Anda meminta aplikasi membuka file CSV berisi 1.000.000 baris hingga layar pertama tampil dan dapat dilihat, digulir, dan diperbesar.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| File | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| CSV besar (.csv)<br>1.048.576 baris, 20 kolom, 116 MB<br>*(Waktu hingga Tampilan Pertama)* | **0,78 s** | 11,30 s (14,5×) | 19,04 s (24,4×) | 137,3 s* (176,0×) |

\* ONLYOFFICE gagal membuka file 1.000.000 baris (habis waktu setelah 5 menit); angkanya diperkirakan sebagai 3,3 kali waktu muat 300.000 barisnya (41,60 s).

### Konversi ke PDF

Waktu sejak Anda memulai konversi dari baris perintah hingga PDF selesai ditulis sepenuhnya.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| File | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Presentasi (.pptx)<br>31 slide, 35,9 MB | **1,42 s** | 8,40 s (5,9×) | 32,26 s (22,8×) | 5,87 s (4,1×) |
| Dokumen (.docx)<br>140–154 halaman dalam bahasa Inggris, 0,12 MB | **0,69 s** | 12,49 s (18,1×) | 3,45 s (5,0×) | 4,19 s (6,1×) |
| Spreadsheet (.xlsx)<br>22 lembar, 29 bagan, 589.000 formula, 13,7 MB | **7,26 s** | 42,94 s (5,9×) | 19,46 s (2,7×) | 24,89 s (3,4×) |

Metode konversi: ibisOffice `ibisOffice --export pdf`; Microsoft Office: dibuka dan disimpan sebagai PDF melalui AppleScript; LibreOffice `soffice --headless --convert-to pdf`; ONLYOFFICE: konverter x2t yang disertakan dalam aplikasi.

### Kondisi pengujian

- Lingkungan: Apple M2 Pro, memori 16 GB, macOS 26.5.1. Versi: ibisOffice 0.1.0 (build pengembangan), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. Diukur pada 29–30 September 2026.
- Setiap angka adalah hasil satu kali jalan. Setiap jalan dimulai dengan semua proses aplikasi sudah dihentikan.
- File dibuat dari data fiktif dan dari dokumen publik yang metadatanya telah dihapus, serta dipublikasikan di `test/benchmark/`.

## Kasus penggunaan

### Aplikasi desktop (macOS, Windows, Linux)

- **Perangkat lunak perkantoran sehari-hari Anda**: buat dan sunting dokumen Word, Excel, dan PowerPoint, lalu simpan dalam format yang sama dengan Office.
- **Periksa dokumen yang Anda terima, seketika**: buka file dari email atau chat tanpa menunggu, dan baca persis seperti saat dibuat di Office. Buku kerja besar dan presentasi panjang juga terbuka dengan cepat.
- **Ekspor ke PDF dan gambar**: ekspor ke PDF atau PNG dari baris perintah tanpa membuka jendela — siap untuk konversi batch dan pemrosesan otomatis di server.

### Edisi web (WebAssembly + WebGPU)

- **Gunakan tanpa instalasi apa pun**: cukup buka di peramban untuk melihat dan menyunting dokumen dengan layar dan rendering yang sama seperti aplikasi desktop. Berfungsi di PC yang tidak memungkinkan instalasi perangkat lunak dan di komputer bersama.
- **Bangun tampilan dan penyuntingan dokumen ke dalam sistem web**: di dalam sistem bisnis, produk SaaS, dan portal, lihat dan sunting dokumen Word, Excel, dan PowerPoint yang terlampir di tempat, dengan tampilan yang sama seperti di Office.
- **Tangani dokumen tanpa mengirimkannya ke server**: rendering dan penyuntingan dilakukan di dalam peramban, sehingga saat Anda membuka file lokal, isinya tidak dikirim ke server eksternal mana pun.

## Tambahkan ibisOffice ke sistem web Anda

Cara tercepat adalah npm. Satu perintah memasukkan edisi peramban ke dalam proyek Anda:

```sh
npm install @ibisjp/ibis-office
```

Paket [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) berisi editor dan loader yang diimpor oleh halaman Anda. `npx ibis-office-copy public/ibisoffice` menyalin editor ke folder yang disajikan server Anda, dan `npm update` mengambil rilis berikutnya. Tanpa npm, gunakan arsip di bawah ini.

Edisi peramban adalah sekumpulan file statis. Unduh [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (edisi peramban dari [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)), periksa dengan [SHA-256-nya](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256), dan letakkan di server web Anda sendiri. Halaman Anda memuatnya dalam `iframe` dan memberikan beberapa fungsi kepada ibisOffice (daftar, buka, dan simpan file); sistem Anda tetap menyimpan file, login, dan izin, sedangkan editor berjalan di peramban pengunjung.

[Menyematkan versi peramban](web-embedding.md) (dalam bahasa Inggris) memuat unduhan dan pemeriksaan, pengaturan minimal (letak file, pengaturan server, halaman terkecil yang membuka dokumen), serta setiap opsi, fungsi, dan event.

## Membangun

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- Di Windows, bangun dengan `cargo build --release -p ibis-office-app` (seluruh workspace menyertakan crate khusus Linux); aplikasinya adalah `target\release\ibisOffice.exe`.
- Di macOS, `scripts/bundle-macos.sh --release` membangun aplikasi di `target/release/ibisOffice.app`.
- Di Linux, `scripts/bundle-linux.sh --release` membangun AppImage di `target/dist/ibisOffice-<version>-Linux.AppImage`, dan `scripts/bundle-flatpak.sh --release` membangun paket Flatpak di `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (membutuhkan `flatpak-builder`).
- Untuk edisi peramban, bangun dengan `scripts/build-web.sh --release` dan sajikan `www/` (peramban dengan WebGPU: Chrome, Edge, Safari 26 atau yang lebih baru).

## Fitur yang sudah diimplementasikan

ibisOffice mengimplementasikan serangkaian fitur yang lengkap untuk dokumen Word (.docx), Excel (.xlsx), dan PowerPoint (.pptx), sepenuhnya sesuai dengan spesifikasi ECMA-376.

Untuk daftar lengkap fitur yang sudah diimplementasikan di ketiga format (lebih dari 1.800 item), silakan lihat:

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Lisensi

ibisOffice **dilisensikan ganda di bawah AGPL-3.0-only dan lisensi komersial**.

- **AGPL-3.0**: gratis digunakan, diubah, dan didistribusikan sebagai perangkat lunak open source. Jika Anda menawarkan versi yang dimodifikasi sebagai layanan melalui jaringan, Anda juga harus mempublikasikan sumbernya di bawah AGPL-3.0. Lihat [LICENSE](../LICENSE).
- **Lisensi komersial**: jika Anda memasukkan ibisOffice ke dalam produk atau layanan yang tidak dapat memenuhi ketentuan AGPL-3.0 (mempublikasikan sumber), silakan gunakan lisensi komersial. Lihat [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

Seluruh hak cipta ibisOffice dimiliki oleh ibis inc., dan itulah yang memungkinkannya ditawarkan di bawah kedua lisensi.

Komponen yang kami gunakan dan pemberitahuan yang diwajibkan lisensinya tercantum dalam [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (untuk setiap build: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). Fork GPUI (Apache-2.0) yang sudah kami modifikasi dipublikasikan sebagai [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu), dan [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## Berkontribusi

Laporan bug, permintaan, dan usulan perbaikan diterima di Issues (saat ini kami belum menerima pull request). Untuk issue yang menyertakan kode, satu baris balasan atas [CLA](CLA.md) kami memungkinkan kami menggunakannya; lihat [CONTRIBUTING.md](CONTRIBUTING.md) (dalam bahasa Inggris). Silakan laporkan masalah keamanan melalui saluran di [SECURITY.md](SECURITY.md), bukan di Issues.

## Merek dagang

Microsoft, Microsoft Office, Microsoft 365, Word, Excel, dan PowerPoint adalah merek dagang terdaftar atau merek dagang dari Microsoft Corporation di Amerika Serikat dan negara lain. LibreOffice adalah merek dagang terdaftar atau merek dagang dari The Document Foundation, dan ONLYOFFICE dari Ascensio System SIA. Semua nama perusahaan dan produk lainnya adalah merek dagang terdaftar atau merek dagang dari pemiliknya masing-masing. ibisOffice tidak berafiliasi, tidak didukung, dan tidak disponsori oleh perusahaan-perusahaan tersebut.

Nama dan logo ibisOffice adalah merek dagang dari ibis inc. Lihat [TRADEMARK.md](TRADEMARK.md) (dalam bahasa Inggris) untuk cara menggunakannya. Apa pun yang didasarkan pada ibisOffice harus menampilkan "Powered by ibisOffice".

---

© ibis inc.
