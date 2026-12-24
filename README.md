# Hope School CRM

crm.hopeschool.uz: o'quv markaz boshqaruvi, ota-ona va o'quvchi kabineti, Telegram bot.

- `backend/`: Rust (axum, SeaORM). SQLite va PostgreSQL'da ishlaydi.
- `web/`: React, TypeScript, Mantine (Bun, Vite). `src/api.gen.ts` qo'lda tahrirlanmaydi.

## Backend

Buyruqlar `backend/` ichida, Rust 1.100 bilan:

```bash
export DATABASE_URL='sqlite://dev.db?mode=rwc' TELEGRAM_WEBHOOK_SECRET=dev
cargo run -- migrate
echo 'parol' | cargo run -- owner "Ism Familiya" 901234567   # birinchi rahbar
cargo run -- api                          # 127.0.0.1:8080
cargo test                                # SQLite
TEST_DATABASE_URL=postgres://... cargo test   # PostgreSQL, bo'sh baza kerak
```

## Frontend

```bash
cd web && bun install && bun run dev
```

API o'zgarsa: `cargo run -- openapi > ../web/openapi.json`, keyin `web/` ichida `bun run gen`.

## Brauzer testlari

Ishlab turgan sinov tizimida, kompyuterdagi Chrome bilan. Testlar ma'lumot qo'shadi, haqiqiy bazada ishlatmang.

```bash
cd e2e && bun install
URL=http://localhost:8092 OWNER_PHONE=... OWNER_PASSWORD=... bunx playwright test
```

CI har o'zgarishda oldingi versiyani o'rnatadi, uzilishsiz yangilanishini o'lchaydi, shu testlarni yuritadi va baza nusxasi tiklanishini tekshiradi. Serverga aynan sinalgan image chiqadi.

## Serverga qo'yish

Bitta image: API va sayt fayllari birga. `deploy/.env.example` dan `deploy/.env` yarating, keyin:

```bash
./deploy/deploy.sh ghcr.io/omadli/hopeschool-crm:<commit>
```

- `main` ga qo'shilgan commit CI'dan o'tsa, serverga o'zi chiqadi (`ci.yml` dagi `deploy`). Serverda alohida `hopeschool` foydalanuvchisi bor, CI kaliti unda faqat `deploy/ci.sh` ni ishga tushira oladi.
- GitHub'da kerak: secret `DEPLOY_SSH_KEY`, variable `DEPLOY_HOST` va `DEPLOY_HOST_KEY`. Baza paroli va boshqa sirlar faqat serverdagi `deploy/.env` da.
- Umumiy nginx sozlamasi: `deploy/host.conf`.
- Yangi 2 nusxa ko'tariladi, sog'lom bo'lsa nginx ularga o'tadi, eskisi so'rovini tugatib o'chadi. Yangisi ishlamasa, eskisi qoladi.
- Ortga qaytish: oldingi commit bilan yana shu buyruq. Shuning uchun migratsiya faqat qo'shadi, eski kod ishlayverishi kerak.
- `BEHIND_PROXY=1`: foydalanuvchi IP'si nginx bergan `X-Real-IP` dan olinadi. Nginx'siz yoqilmaydi.
- HTTPS shart: kirish cookie'si faqat HTTPS'da ishlaydi (`localhost` bundan mustasno).

## Skriptlar

Serverda: `sudo -u hopeschool /home/hopeschool/crm/scripts/<nomi>`.

| Skript | Nima qiladi |
| --- | --- |
| `admin.sh` | Admin ochadi yoki parolini yangilaydi |
| `backup.sh` | Bazadan hozir nusxa oladi, bot sozlangan bo'lsa Telegram'ga yuboradi |
| `tiklash.sh` | Nusxani yoniga tiklaydi, `--almashtir` bilan ishlab turgan baza o'rniga qo'yadi |
| `guruh.sh` | Telegram botini ulaydi: token, hodisalar guruhi va sayt manzilini so'raydi, sayt to'xtamaydi |
| `telegram.sh "matn"` | Dasturchiga xabar yuboradi |
| `holat.sh` | Konteynerlar, sayt javobi, oxirgi nusxa, disk |
| `sozlama.sh db` | Baza yoki nginx'ning yangi sozlamasini qo'llaydi (sayt bir necha soniya to'xtaydi). Oddiy yangilash ularga tegmaydi |
| `loglar.sh [xizmat] [nechta]` | Oxirgi yozuvlar |

## Baza nusxasi

Har kuni 02:00 da `backup` konteyneri nusxa oladi, uni sinov bazasiga tiklab ko'radi, `age` ochiq kaliti bilan shifrlab, 30 kun saqlaydi. `deploy/.env` da bot tokeni va chat raqami bo'lsa, nusxa Telegram'ga ham boradi, nusxa olinmasa ogohlantiradi. Botga `/backup` yozilsa, nusxa hozir olinadi va javob bo'lib keladi (faqat rahbar va guruh admini). Uyga vazifa rasmlari Telegram guruhida turadi, nusxada ularning `file_id`si bor. Maxfiy kalit serverda turmaydi. Tiklash:

```bash
age -d -i kalit.txt crm_23.12.2026_02-00.age | ssh SERVER sudo -u hopeschool /home/hopeschool/crm/scripts/tiklash.sh
```
