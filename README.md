# IT Support RMM (Lightweight)

Aplikasi **Remote Monitoring and Management (RMM)** ringan berbasis **Rust** yang dirancang khusus untuk membantu operasional IT Support skala kecil (kantor dengan < 50 PC). 

Dibangun dengan arsitektur **Client–Server (Agent & Dashboard Web)** menggunakan WebSocket agar ringan, cepat, hemat sumber daya, dan menghasilkan file *executable* tunggal tanpa perlu instalasi *runtime* tambahan.

---

## ✨ Fitur Utama

### 📊 Monitoring Real-Time
- Melihat daftar PC karyawan yang sedang **Online** dari satu halaman Web Dashboard.
- Pemantauan metrik dasar secara berkala:
  - **Hostname** & Sistem Operasi
  - Penggunaan **CPU (%)**
  - Penggunaan **RAM (MB)**
  - Sisa kapasitas **Disk C: (GB)**
  - **Uptime** komputer

### 🛠️ Perintah Quick-Fix & Diagnostik (Allowlist)
Server hanya dapat mengirim perintah yang sudah ditentukan secara eksplisit di dalam kode (*allowlist*) demi keamanan:
- **Flush DNS** — Membersihkan *cache* DNS (`ipconfig /flushdns`).
- **Restart Spooler** — Me-*restart* layanan *Print Spooler* yang macet.
- **Clear Print Queue** — Menghentikan *spooler*, menghapus file antrean printer yang korup di `C:\Windows\System32\spool\PRINTERS`, lalu menyalakannya kembali.
- **Clear Temp** — Membersihkan file sementara di folder `%TEMP%`.
- **Top Processes** — Menampilkan 10 proses dengan konsumsi RAM tertinggi.
- **Kill Process** — Mematikan proses yang *freeze / Not Responding* berdasarkan PID.
- **Ping Test** — Menguji koneksi dari PC karyawan ke IP/domain tertentu (dengan validasi karakter dasar).

### 🔒 Keamanan & Keandalan Dasar
- **Autentikasi Token** — Agent hanya terhubung jika `token` sesuai dengan server.
- **Konfigurasi Terpisah (`config.toml`)** — IP server dan token dapat diubah tanpa perlu *compile* ulang.
- **Auto-Reconnect** — Agent otomatis mencoba menyambung ulang dengan *exponential backoff* (maks. 30 detik) jika koneksi terputus atau PC baru menyala.

---

## 🏗️ Struktur Proyek

Proyek ini menggunakan **Cargo Workspace** yang terdiri dari 3 *crate*:

```text
it-rmm/
├── Cargo.toml                  # Konfigurasi Cargo Workspace
├── shared/                     # Protokol & struktur data JSON bersama
│   └── src/lib.rs
├── server/                     # Server WebSocket (axum) & Web Dashboard
│   └── src/
│       ├── main.rs
│       └── dashboard.html      # UI Dashboard (di-embed ke binary server)
└── agent/                      # Agent pemantau untuk PC karyawan
    ├── config.toml             # Konfigurasi lokal (diabaikan oleh git)
    └── src/main.rs
