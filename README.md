<div align="center">

<img src="web/src/logo.png" alt="Hope School" width="190">

# Hope School CRM

**O'quv markazning hamma ishi bitta joyda:** lidlar, guruhlar, davomat, to'lov, maosh,
ota-ona va o'quvchi kabineti, Telegram bot.

<a href="https://github.com/omadli/hopeschool-crm/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/omadli/hopeschool-crm/ci.yml?branch=main&style=for-the-badge&label=CI&logo=githubactions&logoColor=white"></a>
<a href="https://crm.hopeschool.uz"><img alt="Sayt" src="https://img.shields.io/website?url=https%3A%2F%2Fcrm.hopeschool.uz&style=for-the-badge&label=crm.hopeschool.uz&up_message=ishlayapti&down_message=javob%20yo%27q"></a>

<img alt="Rust" src="https://img.shields.io/badge/Rust-B7410E?style=for-the-badge&logo=rust&logoColor=white">
<img alt="React 19" src="https://img.shields.io/badge/React%2019-149ECA?style=for-the-badge&logo=react&logoColor=white">
<img alt="TypeScript" src="https://img.shields.io/badge/TypeScript-3178C6?style=for-the-badge&logo=typescript&logoColor=white">
<img alt="Mantine 9" src="https://img.shields.io/badge/Mantine%209-339AF0?style=for-the-badge&logo=mantine&logoColor=white">
<img alt="Bun" src="https://img.shields.io/badge/Bun-14151A?style=for-the-badge&logo=bun&logoColor=white">
<img alt="PostgreSQL" src="https://img.shields.io/badge/PostgreSQL-4169E1?style=for-the-badge&logo=postgresql&logoColor=white">
<img alt="SQLite" src="https://img.shields.io/badge/SQLite-003B57?style=for-the-badge&logo=sqlite&logoColor=white">
<img alt="Docker" src="https://img.shields.io/badge/Docker-2496ED?style=for-the-badge&logo=docker&logoColor=white">
<img alt="Telegram bot" src="https://img.shields.io/badge/Telegram%20bot-26A5E4?style=for-the-badge&logo=telegram&logoColor=white">

[Imkoniyatlar](#imkoniyatlar) · [Rasmlar](#rasmlar) · [Qanday ishlaydi](#qanday-ishlaydi) · [Demo](#demo) · [Ishga tushirish](#backend) · [Serverga qo'yish](#serverga-qoyish)

</div>

![Rahbarning bosh sahifasi](rasmlar/rahbar.webp)

## Imkoniyatlar

| Kim | Nima qiladi |
| --- | --- |
| **Rahbar** | Kirim, chiqim va foyda, maosh, chegirmalar, guruhlar, xodimlar va ularning ruxsatlari, tarix |
| **Qabul xodimi** | Lidlar doskasi, qo'ng'iroqlar, sinov darsi, to'lov olish, qarzdorlar, kassani yopish |
| **O'qituvchi** | Davomat, baho, uyga vazifa, darsdan lavhalar, o'z maoshi. Baho tizimini guruhiga o'zi tanlaydi |
| **Ota-ona** | Farzandining davomati, baholari, uyga vazifasi va to'lovi, kabinetda ham, Telegram'da ham |
| **O'quvchi** | Dars jadvali, uyga vazifa, baholar |

- **Formalar:** reklama uchun ariza sahifasi va QR kod, javoblar to'g'ri lidlarga tushadi.
- **Telegram bot:** davomat, baho va vazifa xabarlari, dars eslatmasi, kabinetga parolsiz kirish.
- **Dars ko'chirish:** xona yoki o'qituvchi bandligini tekshiradi, ota-onalarga o'zi xabar beradi.
- **Hech narsa butunlay o'chmaydi:** arxivdan qaytariladi, har bir amal tarixga yoziladi.
- **Excel:** o'quvchilarni fayldan ko'chirish, ro'yxatlarni yuklab olish.

## Rasmlar

Hammasi demodan olingan, odamlar va raqamlar o'ylab topilgan.

| Lidlar | Dars jadvali |
| --- | --- |
| ![Lidlar doskasi](rasmlar/lidlar.webp) | ![Dars jadvali](rasmlar/jadval.webp) |
| **O'quvchi kartasi** | **Qarzdorlar** |
| ![O'quvchi kartasi](rasmlar/oquvchi.webp) | ![Qarzdorlar](rasmlar/qarzdorlar.webp) |
| **Kirim va chiqim** | **Rollar va ruxsatlar** |
| ![Kirim va chiqim](rasmlar/moliya.webp) | ![Rollar](rasmlar/rollar.webp) |

**O'qituvchi telefonda:** bosh sahifa, davomat, baho tizimi, maosh

![O'qituvchi telefonda](rasmlar/telefon-oqituvchi.webp)

**Ota-ona va o'quvchi telefonda:** bosh sahifa, davomat, baholar, o'quvchi kabineti

![Ota-ona va o'quvchi telefonda](rasmlar/telefon-otaona.webp)

## Qanday ishlaydi

### Liddan o'quvchigacha

```mermaid
flowchart LR
    A([Sayt, forma, qo'ng'iroq]) --> B[Yangi]
    B --> C[Bog'lanildi]
    C --> D[Sinov darsida]
    D --> E[O'quvchi bo'ldi]
    B & C & D --> X[Rad etildi]
    E --> F[Davomat, baho, vazifa]
    E --> G[Oylik hisob]
    G --> H[To'lov]
    H --> I[Kassa]
    F --> T[Ota-onaga Telegram xabari]
    H & F --> M[O'qituvchi maoshi]
```

### Tizim tuzilishi

```mermaid
flowchart TB
    U[Brauzer] --> N[Umumiy nginx, HTTPS]
    TG[Telegram] <--> N
    N --> L[Ichki nginx]
    L --> A1[API 1, Rust]
    L --> A2[API 2, Rust]
    A1 & A2 --> DB[(PostgreSQL)]
    A1 & A2 -- xabarlar --> TG
    BK[Kechki nusxa] --> DB
    BK -- shifrlangan .bak --> TG
```

### Davomatdan xabargacha

```mermaid
sequenceDiagram
    actor O as O'qituvchi
    participant S as CRM
    participant N as Xabarlar navbati
    actor P as Ota-ona
    O->>S: Davomat va baho
    S->>S: Saqlaydi, tarixga yozadi
    S->>N: Xabarni navbatga qo'yadi
    Note over N: Adashib bosilganini tuzatishga ozgina vaqt
    N->>P: Telegram'da bitta qisqa xabar
```

### Yangilash

```mermaid
flowchart LR
    P[Pull request] --> T[Backend, frontend va brauzer testlari]
    T --> U[Uzilishsiz yangilanish sinovi]
    U --> Z[Baza nusxasini tiklash sinovi]
    Z --> M[main]
    M --> D[Yangi 2 nusxa ko'tariladi]
    D -->|sog'lom| S[nginx yangisiga o'tadi]
    D -->|ishlamadi| E[Eskisi qoladi]
```

## Demo

**[demo.hopeschool.uz](https://demo.hopeschool.uz)**: rolni tanlab kirasiz va istagancha bosasiz. Ma'lumot har kecha yangidan to'ladi. 

`deploy/demo/yangila.sh` demoni noldan to'ldiradi: soxta soat bilan oxirgi 105 kunning darsi, to'lovi va lidlarini tizimning o'zi orqali kiritadi. Xabarlar haqiqiy Telegram'ga chiqmaydi.

```bash
./deploy/demo/yangila.sh ghcr.io/omadli/hopeschool-crm:<commit>   # 127.0.0.1:8096
```

Umumiy nginx sozlamasi: `deploy/demo/host.conf`.

## Papkalar

- `backend/`: Rust (axum, SeaORM). SQLite va PostgreSQL'da ishlaydi.
- `web/`: React, TypeScript, Mantine (Bun, Vite). `src/api.gen.ts` qo'lda tahrirlanmaydi.
- `e2e/`: brauzer testlari. `deploy/`, `scripts/`: server.

## Backend

Buyruqlar `backend/` ichida, Rust 1.100 bilan:

```bash
export DATABASE_URL='sqlite://dev.db?mode=rwc' TELEGRAM_WEBHOOK_SECRET=mashq-mashq-mashq-mashq-mashq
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
age -d -i kalit.txt crm_23.12.2026_02-00.bak | ssh SERVER sudo -u hopeschool /home/hopeschool/crm/scripts/tiklash.sh
```
