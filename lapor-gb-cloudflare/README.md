# Lapor GB

Formulir laporan penjualan gudang dengan frontend statis, Rust Cloudflare Worker, dan Cloudflare D1.

## Prasyarat

- Akun Cloudflare
- Rust toolchain dan target WebAssembly: `rustup target add wasm32-unknown-unknown`
- Node.js dan npm

After installing Rust with rustup, add the Worker target:

```sh
rustup target add wasm32-unknown-unknown
```

## Pengembangan lokal

```sh
npm ci
```

Buat file `.dev.vars` yang diabaikan Git untuk secret lokal:

```env
APP_KEY="replace-with-a-local-development-key"
```

Siapkan skema D1 lokal:

```sh
npx wrangler d1 execute lapor-gb-db --local --file=schema.sql
```

Jalankan Worker dan frontend secara lokal. Wrangler memakai D1 lokal untuk pengembangan:

```sh
npx wrangler dev
```

Jalankan pemeriksaan Rust sebelum deploy:

```sh
cargo fmt --check
cargo test
```

## Deploy

Login ke Cloudflare. Jika database belum ada, buat database D1 lalu salin `database_id` ke `wrangler.toml`. Terapkan skema remote, atur kunci aplikasi sebagai secret, kemudian deploy:

```sh
npx wrangler login
npx wrangler d1 create lapor-gb-db
npx wrangler d1 execute lapor-gb-db --remote --file=schema.sql
npx wrangler secret put APP_KEY
npx wrangler deploy
```

Jangan masukkan nilai `APP_KEY` ke file konfigurasi atau Git. Pastikan binding D1 bernama `DB` menunjuk ke database yang sama dengan `database_id` di `wrangler.toml`. Jalankan perintah `d1 execute --remote` setelah membuat database atau saat menerapkan perubahan skema.

## API

- `GET /api/ping` — pemeriksaan koneksi
- `GET /api/tx` — ambil laporan
- `POST /api/tx` — simpan satu laporan atau array laporan
- `DELETE /api/tx/{id}` — hapus laporan

Semua endpoint API memerlukan header `x-app-key` yang sama dengan secret `APP_KEY`. Skema D1 di `schema.sql` dan format data yang dipakai frontend tetap dipertahankan.
