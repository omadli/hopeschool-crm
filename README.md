# Hope School CRM

crm.hopeschool.uz: o'quv markaz boshqaruvi, ota-ona va o'quvchi kabineti, Telegram bot.

- `backend/`: Rust (axum, SeaORM). SQLite va PostgreSQL'da ishlaydi.
- `web/`: React, TypeScript, Mantine (Bun, Vite). `src/api.gen.ts` qo'lda tahrirlanmaydi.

## Backend

Buyruqlar `backend/` ichida, Rust 1.100 bilan:

```bash
export DATABASE_URL='sqlite://dev.db?mode=rwc' TELEGRAM_WEBHOOK_SECRET=dev
cargo run -- migrate
cargo run -- api                          # 127.0.0.1:8080
cargo test                                # SQLite
TEST_DATABASE_URL=postgres://... cargo test   # PostgreSQL, bo'sh baza kerak
```

## Frontend

```bash
cd web && bun install && bun run dev
```

API o'zgarsa: `cargo run -- openapi > ../web/openapi.json`, keyin `web/` ichida `bun run gen`.
