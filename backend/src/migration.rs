//! Qoida: migratsiya faqat qo'shadi (jadval, ustun, indeks). Deploy paytida
//! eski va yangi kod bitta bazada ishlaydi, SQLite esa ustunni o'zgartira olmaydi.
use sea_orm::{ConnectionTrait, DbBackend};
use sea_orm_migration::{prelude::*, schema::*};

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(M0001),
            Box::new(M0002),
            Box::new(M0003),
            Box::new(M0004),
            Box::new(M0005),
            Box::new(M0006),
            Box::new(M0007),
            Box::new(M0008),
            Box::new(M0009),
            Box::new(M0010),
            Box::new(M0011),
            Box::new(M0012),
            Box::new(M0013),
            Box::new(M0014),
            Box::new(M0015),
            Box::new(M0016),
            Box::new(M0017),
            Box::new(M0018),
            Box::new(M0019),
            Box::new(M0020),
            Box::new(M0021),
            Box::new(M0022),
            Box::new(M0023),
            Box::new(M0024),
        ]
    }
}

struct M0001;

impl MigrationName for M0001 {
    fn name(&self) -> &str {
        "m0001_boshlangich"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0001 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("payment")
                .col(big_integer("id").auto_increment().primary_key())
                .col(big_integer("amount").check(Expr::col("amount").gt(0)))
                .col(date("paid_on"))
                .col(string("idempotency_key").unique_key())
                .col(timestamp_with_time_zone("created_at"))
                .to_owned(),
        )
        .await?;
        m.create_table(
            Table::create()
                .table("telegram_update")
                .col(big_integer("update_id").primary_key())
                .col(timestamp_with_time_zone("received_at"))
                .to_owned(),
        )
        .await
    }
}

struct M0002;

impl MigrationName for M0002 {
    fn name(&self) -> &str {
        "m0002_kirish_va_sozlamalar"
    }
}

/// (ro'yxat, kalit, nomi, rangi, qiymati). Kalitlisi dastur mantig'iga bog'langan.
type Item = (
    &'static str,
    Option<&'static str>,
    &'static str,
    Option<&'static str>,
    Option<i32>,
);
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    ("stages", Some("new"), "Yangi", Some("brand"), Some(1)),
    ("stages", None, "Bog'lanildi", Some("yellow"), Some(5)),
    ("stages", Some("trial"), "Sinov darsida", Some("violet"), None),
    ("stages", Some("student"), "O'quvchi bo'ldi", Some("green"), None),
    ("stages", Some("rejected"), "Rad etildi", Some("gray"), None),
    ("sources", Some("site"), "Sayt", Some("brand"), None),
    ("sources", Some("telegram"), "Telegram", Some("cyan"), None),
    ("sources", Some("instagram"), "Instagram", Some("pink"), None),
    ("sources", None, "Facebook", Some("brand"), None),
    ("sources", None, "Tanish orqali", Some("green"), None),
    ("sources", None, "O'zi keldi", Some("orange"), None),
    ("tags", None, "Issiq", Some("red"), None),
    ("tags", None, "Narx so'radi", Some("orange"), None),
    ("tags", None, "Keyinroq", Some("cyan"), None),
    ("calls", None, "Gaplashildi", Some("green"), None),
    ("calls", None, "Ko'tarmadi", Some("orange"), None),
    ("calls", None, "Keyinroq so'radi", Some("cyan"), None),
    ("calls", None, "Raqam xato", Some("red"), None),
    ("rejects", None, "Narxi to'g'ri kelmadi", None, None),
    ("rejects", None, "Vaqti to'g'ri kelmadi", None, None),
    ("rejects", None, "Javob bermadi", None, None),
    ("rejects", None, "Boshqa markazni tanladi", None, None),
    ("methods", Some("cash"), "Naqd", Some("brand"), None),
    ("methods", None, "Karta", Some("teal"), None),
    ("methods", None, "O'tkazma", Some("violet"), None),
    ("costs", Some("salary"), "Maosh", Some("brand"), None),
    ("costs", Some("ads"), "Reklama", Some("pink"), None),
    ("costs", None, "Ijara", Some("orange"), None),
    ("costs", None, "Kommunal", Some("cyan"), None),
    ("costs", None, "Jihoz va kitob", Some("violet"), None),
    ("discounts", None, "Aka-uka, opa-singil", Some("brand"), Some(10)),
    ("discounts", None, "A'lochi", Some("green"), Some(20)),
    ("discounts", None, "Ijtimoiy yordam", Some("orange"), Some(30)),
    ("discounts", None, "Xodim farzandi", Some("violet"), Some(50)),
    ("pauses", None, "Kasallik", None, None),
    ("pauses", None, "Safar", None, None),
    ("pauses", None, "Maktabda imtihon", None, None),
    ("replies", None, "Assalomu alaykum, {ism}! Bu {markaz}. Arizangizni oldik, qaysi vaqtda qo'ng'iroq qilsak qulay?", None, None),
    ("replies", None, "{ism}, birinchi darslar bepul. Qaysi kuni kela olasiz?", None, None),
    ("messages", None, "{ism} darsga kelmadi. Sababini yozib yuboring, iltimos.", None, None),
    ("messages", None, "{ism} darslarda juda yaxshi qatnashyapti. Rahmat!", None, None),
];
#[rustfmt::skip]
const ROLES: &[(Option<&str>, &str, &str, &str)] = &[
    (Some("owner"), "Rahbar", "Hammasini ko'radi va o'zgartiradi", "{}"),
    (None, "Filial rahbari", "O'z filialini to'liq boshqaradi", r#"{"lidlar":2,"davomat":2,"oquvchilar":2,"guruhlar":2,"oqituvchilar":1,"tolovlar":2,"kassa":2,"moliya":2,"xabarlar":2,"telefon":2,"maosh":2,"chegirma":2,"muzlat":2,"arxiv":2,"excel":2,"topshir":2,"kochir":2}"#),
    (None, "Qabul xodimi", "Arizalar, o'quvchilar va to'lov qabul qilish", r#"{"lidlar":2,"davomat":1,"oquvchilar":2,"guruhlar":1,"oqituvchilar":1,"tolovlar":2,"kassa":2,"xabarlar":2,"telefon":2,"muzlat":2}"#),
    (Some("teacher"), "O'qituvchi", "Faqat o'z guruhlari va o'quvchilari", r#"{"davomat":2,"oquvchilar":2,"xabarlar":2,"telefon":2,"maosh":2,"excel":2}"#),
];

fn id() -> ColumnDef {
    big_integer("id").auto_increment().primary_key().take()
}
fn link(column: &str, table: &'static str) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .from_col(Alias::new(column))
        .to(table, "id")
        .to_owned()
}

#[async_trait::async_trait]
impl MigrationTrait for M0002 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let tables = [
            Table::create()
                .table("account")
                .col(id())
                .col(string("phone").unique_key())
                .col(big_integer_null("telegram_id").unique_key())
                .col(text_null("password_hash"))
                .col(boolean("must_change"))
                .col(timestamp_with_time_zone("created_at"))
                .to_owned(),
            Table::create()
                .table("login")
                .col(id())
                .col(timestamp_with_time_zone("at"))
                .col(string("phone"))
                .col(big_integer_null("account_id"))
                .col(boolean("ok"))
                .col(string("how"))
                .col(string("ip"))
                .col(text("agent"))
                .col(string_null("device"))
                .col(boolean("new_device"))
                .foreign_key(&mut link("account_id", "account"))
                .to_owned(),
            Table::create()
                .table("session")
                .col(id())
                .col(big_integer("account_id"))
                .col(big_integer("login_id"))
                .col(string("token_hash").unique_key())
                .col(timestamp_with_time_zone("seen_at"))
                .col(timestamp_with_time_zone("expires_at"))
                .col(timestamp_with_time_zone_null("ended_at"))
                .foreign_key(&mut link("account_id", "account"))
                .foreign_key(&mut link("login_id", "login"))
                .to_owned(),
            Table::create()
                .table("role")
                .col(id())
                .col(string_null("key").unique_key())
                .col(string("name"))
                .col(text("note"))
                .col(text("can"))
                .col(timestamp_with_time_zone_null("archived_at"))
                .to_owned(),
            Table::create()
                .table("branch")
                .col(id())
                .col(string("name"))
                .col(text("address"))
                .col(text("map_url"))
                .col(timestamp_with_time_zone_null("archived_at"))
                .to_owned(),
            Table::create()
                .table("staff")
                .col(id())
                .col(big_integer("account_id").unique_key())
                .col(big_integer("role_id"))
                .col(big_integer_null("branch_id"))
                .col(string("name"))
                .col(timestamp_with_time_zone("created_at"))
                .col(timestamp_with_time_zone_null("archived_at"))
                .foreign_key(&mut link("account_id", "account"))
                .foreign_key(&mut link("role_id", "role"))
                .foreign_key(&mut link("branch_id", "branch"))
                .to_owned(),
            Table::create()
                .table("list_item")
                .col(id())
                .col(string("list"))
                .col(string_null("key"))
                .col(text("name"))
                .col(string_null("color"))
                .col(integer_null("value"))
                .col(integer("position"))
                .col(timestamp_with_time_zone_null("archived_at"))
                .to_owned(),
            Table::create()
                .table("setting")
                .col(string("key").primary_key())
                .col(text("value"))
                .to_owned(),
            Table::create()
                .table("audit")
                .col(id())
                .col(timestamp_with_time_zone("at"))
                .col(big_integer_null("staff_id"))
                .col(string("who"))
                .col(string("kind"))
                .col(text("what"))
                .col(text("changes"))
                .to_owned(),
        ];
        for table in tables {
            m.create_table(table).await?;
        }
        for (name, table, columns) in [
            ("ix_login_phone_at", "login", ["phone", "at"]),
            ("ix_login_ip_at", "login", ["ip", "at"]),
            ("ix_login_account", "login", ["account_id", "at"]),
            ("ix_session_account", "session", ["account_id", "ended_at"]),
            ("ix_session_login", "session", ["login_id", "ended_at"]),
            ("ix_audit_who_at", "audit", ["who", "at"]),
        ] {
            let mut index = Index::create().name(name).table(table).to_owned();
            for column in columns {
                index.col(column);
            }
            m.create_index(index).await?;
        }

        // Tarixni ilova ham, xato kod ham o'zgartira olmasin.
        let db = m.get_connection();
        if m.get_database_backend() == DbBackend::Sqlite {
            for what in ["UPDATE", "DELETE"] {
                db.execute_unprepared(&format!("CREATE TRIGGER audit_no_{what} BEFORE {what} ON audit BEGIN SELECT RAISE(ABORT, 'audit faqat qoshiladi'); END")).await?;
            }
        } else {
            db.execute_unprepared("CREATE FUNCTION audit_locked() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'audit faqat qoshiladi'; END $$").await?;
            db.execute_unprepared("CREATE TRIGGER audit_locked BEFORE UPDATE OR DELETE OR TRUNCATE ON audit FOR EACH STATEMENT EXECUTE FUNCTION audit_locked()").await?;
        }

        let mut roles = Query::insert()
            .into_table("role")
            .columns(["key", "name", "note", "can"])
            .to_owned();
        for &(key, name, note, can) in ROLES {
            roles.values_panic([
                key.map(str::to_owned).into(),
                name.into(),
                note.into(),
                can.into(),
            ]);
        }
        m.execute(roles).await?;
        let mut items = Query::insert()
            .into_table("list_item")
            .columns(["list", "key", "name", "color", "value", "position"])
            .to_owned();
        for (i, &(list, key, name, color, value)) in ITEMS.iter().enumerate() {
            items.values_panic([
                list.into(),
                key.map(str::to_owned).into(),
                name.into(),
                color.map(str::to_owned).into(),
                value.into(),
                (i as i32).into(),
            ]);
        }
        m.execute(items).await
    }
}

struct M0003;

impl MigrationName for M0003 {
    fn name(&self) -> &str {
        "m0003_oquvchi_guruh_jadval"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0003 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let archived = || timestamp_with_time_zone_null("archived_at");
        let tables = [
            Table::create()
                .table("course")
                .col(id())
                .col(string("name"))
                .col(text("note"))
                .col(big_integer_null("price").check(Expr::col("price").gte(0)))
                .col(archived())
                .to_owned(),
            Table::create()
                .table("room")
                .col(id())
                .col(big_integer("branch_id"))
                .col(string("name"))
                .col(archived())
                .foreign_key(&mut link("branch_id", "branch"))
                .to_owned(),
            Table::create()
                .table("holiday")
                .col(id())
                .col(string("name"))
                .col(date("from_day"))
                .col(date("to_day"))
                .col(archived())
                .to_owned(),
            Table::create()
                .table("study_group")
                .col(id())
                .col(string("name"))
                .col(big_integer_null("course_id"))
                .col(big_integer("branch_id"))
                .col(big_integer("teacher_id"))
                .col(string("color"))
                .col(big_integer("price").check(Expr::col("price").gte(0)))
                .col(integer("capacity").check(Expr::col("capacity").gt(0)))
                .col(timestamp_with_time_zone("created_at"))
                .col(archived())
                .foreign_key(&mut link("course_id", "course"))
                .foreign_key(&mut link("branch_id", "branch"))
                .foreign_key(&mut link("teacher_id", "staff"))
                .to_owned(),
            Table::create()
                .table("group_plan")
                .col(id())
                .col(big_integer("group_id"))
                .col(date("from_day"))
                .col(string("days"))
                .col(string("start"))
                .col(string("end"))
                .col(big_integer("room_id"))
                .foreign_key(&mut link("group_id", "study_group"))
                .foreign_key(&mut link("room_id", "room"))
                .to_owned(),
            Table::create()
                .table("lesson_move")
                .col(id())
                .col(big_integer("group_id"))
                .col(date("from_day"))
                .col(date("to_day"))
                .col(string("start"))
                .col(string("end"))
                .col(big_integer("room_id"))
                .col(text("reason"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .col(timestamp_with_time_zone_null("cancelled_at"))
                .foreign_key(&mut link("group_id", "study_group"))
                .foreign_key(&mut link("room_id", "room"))
                .to_owned(),
            Table::create()
                .table("student")
                .col(id())
                .col(string("name"))
                .col(string_null("phone"))
                .col(string("parent_name"))
                .col(string_null("parent_phone"))
                .col(timestamp_with_time_zone("created_at"))
                .col(archived())
                .to_owned(),
            Table::create()
                .table("student_note")
                .col(id())
                .col(big_integer("student_id"))
                .col(timestamp_with_time_zone("at"))
                .col(string("who"))
                .col(text("text"))
                .foreign_key(&mut link("student_id", "student"))
                .to_owned(),
            Table::create()
                .table("enroll")
                .col(id())
                .col(big_integer("student_id"))
                .col(big_integer("group_id"))
                .col(date("from_day"))
                .col(date_null("to_day"))
                .col(boolean("trial"))
                .col(date_null("paid_from"))
                .col(big_integer("opening_debt").check(Expr::col("opening_debt").gte(0)))
                .col(string_null("closed_by"))
                .col(string("who"))
                .foreign_key(&mut link("student_id", "student"))
                .foreign_key(&mut link("group_id", "study_group"))
                .to_owned(),
        ];
        for table in tables {
            m.create_table(table).await?;
        }
        // Qoidani bazaning o'zi ushlab turadi. Shartli indeks SQLite'da ham, PostgreSQL'da ham bir xil yoziladi.
        for sql in [
            "CREATE UNIQUE INDEX ux_enroll_open ON enroll (student_id, group_id) WHERE to_day IS NULL",
            "CREATE UNIQUE INDEX ux_move_from ON lesson_move (group_id, from_day) WHERE cancelled_at IS NULL",
            "CREATE UNIQUE INDEX ux_move_to ON lesson_move (group_id, to_day) WHERE cancelled_at IS NULL",
            "CREATE UNIQUE INDEX ux_plan_from ON group_plan (group_id, from_day)",
            "CREATE INDEX ix_enroll_group ON enroll (group_id, to_day)",
            "CREATE INDEX ix_enroll_student ON enroll (student_id)",
            "CREATE INDEX ix_student_phone ON student (phone)",
            "CREATE INDEX ix_student_parent ON student (parent_phone)",
            "CREATE INDEX ix_note_student ON student_note (student_id)",
            "CREATE INDEX ix_room_branch ON room (branch_id)",
            // Jadvalni o'zgartiruvchilar shu qatorda navbat kutadi.
            "INSERT INTO setting (key, value) VALUES ('lock.schedule', '')",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0004;

impl MigrationName for M0004 {
    fn name(&self) -> &str {
        "m0004_davomat_baho_vazifa"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0004 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let tables = [
            Table::create()
                .table("lesson")
                .col(id())
                .col(big_integer("group_id"))
                .col(date("day"))
                .col(string("start"))
                .col(string("end"))
                .col(big_integer("room_id"))
                .col(big_integer("teacher_id"))
                .col(text("homework"))
                .foreign_key(&mut link("group_id", "study_group"))
                .foreign_key(&mut link("room_id", "room"))
                .foreign_key(&mut link("teacher_id", "staff"))
                .to_owned(),
            Table::create()
                .table("mark")
                .col(id())
                .col(big_integer("lesson_id"))
                .col(big_integer("enroll_id"))
                // Dars kuni. Shu yerda ham turadi: o'quvchining oxirgi belgilari indeksdan topiladi.
                .col(date("day"))
                .col(string_null("came"))
                .col(text("reason"))
                .col(integer_null("grade").check(Expr::col("grade").between(2, 5)))
                .col(text("remark"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .foreign_key(&mut link("lesson_id", "lesson"))
                .foreign_key(&mut link("enroll_id", "enroll"))
                .to_owned(),
            Table::create()
                .table("photo")
                .col(id())
                .col(big_integer("lesson_id"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .col(blob("bytes"))
                .foreign_key(&mut link("lesson_id", "lesson"))
                .to_owned(),
        ];
        for table in tables {
            m.create_table(table).await?;
        }
        for sql in [
            "CREATE UNIQUE INDEX ux_lesson_day ON lesson (group_id, day)",
            "CREATE INDEX ix_lesson_day ON lesson (day)",
            "CREATE UNIQUE INDEX ux_mark ON mark (lesson_id, enroll_id)",
            "CREATE INDEX ix_mark_enroll ON mark (enroll_id, day)",
            "CREATE INDEX ix_photo_lesson ON photo (lesson_id)",
            "CREATE INDEX ix_student_name ON student (name, id)",
            "CREATE INDEX ix_enroll_now ON enroll (group_id, trial, student_id) WHERE to_day IS NULL",
            // Dars qoldirgani bo'yicha bog'lanish ham o'quvchi izohi, faqat qaysi o'qishiga tegishli ekani yoziladi.
            "ALTER TABLE student_note ADD COLUMN enroll_id bigint",
            "CREATE INDEX ix_note_enroll ON student_note (enroll_id)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0005;

impl MigrationName for M0005 {
    fn name(&self) -> &str {
        "m0005_telegram_guruhi"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0005 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("bot_state")
                .col(string("key").primary_key())
                .col(big_integer("value"))
                .to_owned(),
        )
        .await?;
        for sql in [
            "INSERT INTO bot_state (key, value) VALUES ('navbatchi', 0)",
            "ALTER TABLE photo ADD COLUMN file_id text",
            "CREATE INDEX ix_photo_wait ON photo (id) WHERE file_id IS NULL",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0006;

impl MigrationName for M0006 {
    fn name(&self) -> &str {
        "m0006_bot_xabarlari"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0006 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let tables = [
            Table::create()
                .table("chat")
                .col(big_integer("telegram_id").primary_key())
                .col(string("phone"))
                .col(timestamp_with_time_zone("linked_at"))
                .col(timestamp_with_time_zone_null("off_at"))
                .to_owned(),
            Table::create()
                .table("message")
                .col(id())
                .col(big_integer("telegram_id"))
                .col(string("kind"))
                .col(big_integer("lesson_id"))
                .col(big_integer("enroll_id"))
                .col(big_integer("due"))
                .col(text("last"))
                .col(timestamp_with_time_zone_null("sent_at"))
                .col(text("error"))
                .foreign_key(
                    ForeignKey::create()
                        .from_col("telegram_id")
                        .to("chat", "telegram_id"),
                )
                .foreign_key(&mut link("lesson_id", "lesson"))
                .foreign_key(&mut link("enroll_id", "enroll"))
                .to_owned(),
        ];
        for table in tables {
            m.create_table(table).await?;
        }
        for sql in [
            "CREATE INDEX ix_chat_phone ON chat (phone)",
            "CREATE UNIQUE INDEX ux_message ON message (telegram_id, kind, lesson_id, enroll_id)",
            "CREATE INDEX ix_message_wait ON message (due, id) WHERE sent_at IS NULL AND error = ''",
            "INSERT INTO bot_state (key, value) VALUES ('xabarchi', 0)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0007;

impl MigrationName for M0007 {
    fn name(&self) -> &str {
        "m0007_dars_eslatmasi"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0007 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("reminder")
                .col(id())
                .col(big_integer("telegram_id"))
                .col(big_integer("group_id"))
                .col(date("day"))
                .col(string("start"))
                .foreign_key(
                    ForeignKey::create()
                        .from_col("telegram_id")
                        .to("chat", "telegram_id"),
                )
                .foreign_key(&mut link("group_id", "study_group"))
                .to_owned(),
        )
        .await?;
        let sql = "CREATE UNIQUE INDEX ux_reminder ON reminder (day, group_id, telegram_id, start)";
        m.get_connection().execute_unprepared(sql).await?;
        Ok(())
    }
}

struct M0008;

impl MigrationName for M0008 {
    fn name(&self) -> &str {
        "m0008_xabar_yuborish"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0008 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let tables = [
            Table::create()
                .table("letter")
                .col(id())
                .col(big_integer("staff_id"))
                .col(big_integer_null("branch_id"))
                .col(string("who"))
                .col(text("title"))
                .col(text("text"))
                .col(integer("missed"))
                .col(timestamp_with_time_zone("at"))
                .foreign_key(&mut link("staff_id", "staff"))
                .foreign_key(&mut link("branch_id", "branch"))
                .to_owned(),
            Table::create()
                .table("letter_to")
                .col(id())
                .col(big_integer("letter_id"))
                .col(big_integer("telegram_id"))
                .col(text("names"))
                .col(boolean("parent"))
                .col(timestamp_with_time_zone_null("sent_at"))
                .col(text("error"))
                .col(text("reply"))
                .col(timestamp_with_time_zone_null("replied_at"))
                .foreign_key(&mut link("letter_id", "letter"))
                .foreign_key(
                    ForeignKey::create()
                        .from_col("telegram_id")
                        .to("chat", "telegram_id"),
                )
                .to_owned(),
        ];
        for table in tables {
            m.create_table(table).await?;
        }
        for sql in [
            "CREATE UNIQUE INDEX ux_letter_to ON letter_to (letter_id, telegram_id)",
            "CREATE INDEX ix_letter_to_chat ON letter_to (telegram_id, id)",
            "CREATE INDEX ix_letter_to_wait ON letter_to (id) WHERE sent_at IS NULL AND error = ''",
            "CREATE INDEX ix_letter_staff ON letter (staff_id, id)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0009;

impl MigrationName for M0009 {
    fn name(&self) -> &str {
        "m0009_eslatmalar"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0009 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("todo")
                .col(id())
                .col(big_integer("staff_id"))
                .col(big_integer("author_id"))
                .col(text("text"))
                .col(string("repeat"))
                .col(timestamp_with_time_zone("start_at"))
                .col(timestamp_with_time_zone_null("next_at"))
                .col(timestamp_with_time_zone_null("due_at"))
                .col(timestamp_with_time_zone_null("done_at"))
                .col(timestamp_with_time_zone_null("archived_at"))
                .foreign_key(&mut link("staff_id", "staff"))
                .foreign_key(&mut link("author_id", "staff"))
                .to_owned(),
        )
        .await?;
        for sql in [
            "CREATE INDEX ix_todo_next ON todo (next_at) WHERE next_at IS NOT NULL",
            "CREATE INDEX ix_todo_staff ON todo (staff_id)",
            "CREATE INDEX ix_todo_author ON todo (author_id)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0010;

impl MigrationName for M0010 {
    fn name(&self) -> &str {
        "m0010_tolovlar"
    }
}

/// M0001 dagi `payment` sinov jadvali edi, ishlatilmaydi: SQLite unga majburiy ustun qo'sha olmaydi.
#[async_trait::async_trait]
impl MigrationTrait for M0010 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("charge")
                .col(id())
                .col(big_integer("student_id"))
                .col(big_integer("group_id"))
                .col(date("month"))
                .col(big_integer("price").check(Expr::col("price").gte(0)))
                .col(integer("lessons"))
                .col(integer("of_lessons"))
                .col(big_integer("amount").check(Expr::col("amount").gte(0)))
                .col(date("due"))
                .foreign_key(&mut link("student_id", "student"))
                .foreign_key(&mut link("group_id", "study_group"))
                .to_owned(),
        )
        .await?;
        m.create_table(
            Table::create()
                .table("receipt")
                .col(id())
                .col(big_integer("student_id"))
                .col(big_integer("group_id"))
                .col(big_integer("branch_id"))
                .col(big_integer("method_id"))
                .col(big_integer("amount").check(Expr::col("amount").gt(0)))
                .col(boolean("back"))
                .col(big_integer_null("reverses_id").unique_key())
                .col(date("day"))
                .col(text("note"))
                .col(string("key").unique_key())
                .col(big_integer("staff_id"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .foreign_key(&mut link("student_id", "student"))
                .foreign_key(&mut link("group_id", "study_group"))
                .foreign_key(&mut link("branch_id", "branch"))
                .foreign_key(&mut link("method_id", "list_item"))
                .foreign_key(&mut link("reverses_id", "receipt"))
                .foreign_key(&mut link("staff_id", "staff"))
                .to_owned(),
        )
        .await?;
        for sql in [
            // Bitta oy ikki marta yozilmaydi.
            "CREATE UNIQUE INDEX ux_charge_month ON charge (student_id, group_id, month)",
            "CREATE INDEX ix_charge_group ON charge (group_id, month)",
            "CREATE INDEX ix_receipt_student ON receipt (student_id, group_id)",
            "CREATE INDEX ix_receipt_day ON receipt (day)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0011;

impl MigrationName for M0011 {
    fn name(&self) -> &str {
        "m0011_chegirma_va_muzlatish"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0011 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("discount")
                .col(id())
                .col(big_integer("student_id"))
                .col(big_integer("group_id"))
                .col(big_integer("kind_id"))
                .col(boolean("percent"))
                .col(big_integer("value").check(Expr::col("value").gt(0)))
                .col(date("from_month"))
                .col(date_null("to_month"))
                .col(text("note"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .col(timestamp_with_time_zone_null("archived_at"))
                .foreign_key(&mut link("student_id", "student"))
                .foreign_key(&mut link("group_id", "study_group"))
                .foreign_key(&mut link("kind_id", "list_item"))
                .to_owned(),
        )
        .await?;
        m.create_table(
            Table::create()
                .table("pause")
                .col(id())
                .col(big_integer("enroll_id"))
                .col(big_integer("kind_id"))
                .col(date("from_day"))
                .col(date("to_day"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .foreign_key(&mut link("enroll_id", "enroll"))
                .foreign_key(&mut link("kind_id", "list_item"))
                .to_owned(),
        )
        .await?;
        for sql in [
            "ALTER TABLE charge ADD COLUMN discount BIGINT NOT NULL DEFAULT 0",
            "CREATE INDEX ix_discount_student ON discount (student_id, group_id)",
            "CREATE INDEX ix_discount_group ON discount (group_id)",
            "CREATE INDEX ix_pause_enroll ON pause (enroll_id)",
            "CREATE INDEX ix_pause_to ON pause (to_day)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0012;

impl MigrationName for M0012 {
    fn name(&self) -> &str {
        "m0012_kassa"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0012 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("till_close")
                .col(id())
                .col(big_integer("branch_id"))
                .col(date("day"))
                .col(big_integer("opening"))
                .col(big_integer("income"))
                .col(big_integer("outgo"))
                .col(big_integer("counted").check(Expr::col("counted").gte(0)))
                .col(big_integer("handed").check(Expr::col("handed").gte(0)))
                .col(big_integer("diff"))
                .col(text("note"))
                .col(big_integer("receipt_upto"))
                .col(big_integer("staff_id"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .foreign_key(&mut link("branch_id", "branch"))
                .foreign_key(&mut link("staff_id", "staff"))
                .to_owned(),
        )
        .await?;
        for sql in [
            "CREATE INDEX ix_till_close_branch ON till_close (branch_id, id)",
            "CREATE INDEX ix_receipt_branch ON receipt (branch_id, id)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0013;

impl MigrationName for M0013 {
    fn name(&self) -> &str {
        "m0013_xarajatlar"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0013 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("expense")
                .col(id())
                .col(big_integer_null("branch_id"))
                .col(big_integer("kind_id"))
                .col(big_integer("amount").check(Expr::col("amount").gt(0)))
                .col(boolean("cash"))
                .col(date("day"))
                .col(text("note"))
                .col(big_integer_null("reverses_id").unique_key())
                .col(string("key").unique_key())
                .col(big_integer("staff_id"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .foreign_key(&mut link("branch_id", "branch"))
                .foreign_key(&mut link("kind_id", "list_item"))
                .foreign_key(&mut link("reverses_id", "expense"))
                .foreign_key(&mut link("staff_id", "staff"))
                .to_owned(),
        )
        .await?;
        for sql in [
            "ALTER TABLE till_close ADD COLUMN spent BIGINT NOT NULL DEFAULT 0",
            "ALTER TABLE till_close ADD COLUMN expense_upto BIGINT NOT NULL DEFAULT 0",
            "CREATE INDEX ix_expense_day ON expense (day)",
            "CREATE INDEX ix_expense_branch ON expense (branch_id, id)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0024;

impl MigrationName for M0024 {
    fn name(&self) -> &str {
        "m0024_yaqinlar"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0024 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("relative")
                .col(id())
                .col(big_integer("student_id"))
                .col(string("name"))
                .col(string("phone"))
                .foreign_key(&mut link("student_id", "student"))
                .to_owned(),
        )
        .await?;
        for sql in [
            "CREATE UNIQUE INDEX ux_relative ON relative (student_id, phone)",
            "CREATE INDEX ix_relative_phone ON relative (phone)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0023;

impl MigrationName for M0023 {
    fn name(&self) -> &str {
        "m0023_bekor_va_qoshimcha_dars"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0023 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("lesson_change")
                .col(id())
                .col(big_integer("group_id"))
                .col(date("day"))
                .col(boolean("extra"))
                .col(string("start"))
                .col(string("end"))
                .col(big_integer("room_id"))
                .col(text("reason"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .col(timestamp_with_time_zone_null("cancelled_at"))
                .foreign_key(&mut link("group_id", "study_group"))
                .foreign_key(&mut link("room_id", "room"))
                .to_owned(),
        )
        .await?;
        let sql = "CREATE UNIQUE INDEX ux_change_day ON lesson_change (group_id, day, extra) WHERE cancelled_at IS NULL";
        m.get_connection().execute_unprepared(sql).await?;
        Ok(())
    }
}

struct M0022;

impl MigrationName for M0022 {
    fn name(&self) -> &str {
        "m0022_baho_tizimi"
    }
}

/// Eski `grade` ustunida 2-5 cheklovi bor, SQLite uni olib tashlay olmaydi. Baho endi yangi ustunlarda.
#[async_trait::async_trait]
impl MigrationTrait for M0022 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        for sql in [
            "ALTER TABLE study_group ADD COLUMN scale INTEGER NOT NULL DEFAULT 5",
            "ALTER TABLE mark ADD COLUMN points INTEGER",
            "ALTER TABLE mark ADD COLUMN out_of INTEGER",
            "UPDATE mark SET points = grade, out_of = 5 WHERE grade IS NOT NULL",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0021;

impl MigrationName for M0021 {
    fn name(&self) -> &str {
        "m0021_lavha_ruxsati"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0021 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        for sql in [
            "ALTER TABLE staff ADD COLUMN shares BOOLEAN NOT NULL DEFAULT FALSE",
            "ALTER TABLE album ADD COLUMN saved_at TIMESTAMP WITH TIME ZONE",
            "ALTER TABLE album ADD COLUMN tell BOOLEAN NOT NULL DEFAULT FALSE",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0020;

impl MigrationName for M0020 {
    fn name(&self) -> &str {
        "m0020_lavhalar"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0020 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let album = Table::create()
            .table("album")
            .col(id())
            .col(big_integer("group_id"))
            .col(date("day"))
            .col(string("who"))
            .col(text("note"))
            .col(timestamp_with_time_zone_null("sent_at"))
            .foreign_key(&mut link("group_id", "study_group"))
            .to_owned();
        let shot = Table::create()
            .table("shot")
            .col(id())
            .col(big_integer("album_id"))
            .col(boolean("video"))
            .col(integer("size"))
            .col(integer("width"))
            .col(integer("height"))
            .col(integer("secs"))
            .col(string_null("file_id"))
            .col(string("thumb_id").default(""))
            .col(text("error"))
            .col(timestamp_with_time_zone("at"))
            .foreign_key(&mut link("album_id", "album"))
            .to_owned();
        let part = Table::create()
            .table("shot_part")
            .col(big_integer("shot_id"))
            .col(integer("n"))
            .col(blob("bytes"))
            .primary_key(Index::create().col("shot_id").col("n"))
            .foreign_key(&mut link("shot_id", "shot"))
            .to_owned();
        for table in [album, shot, part] {
            m.create_table(table).await?;
        }
        for sql in [
            "CREATE INDEX ix_album_group ON album (group_id, day)",
            // Bitta darsda yuborilmagan albom bitta.
            "CREATE UNIQUE INDEX ux_album_draft ON album (group_id, day) WHERE sent_at IS NULL",
            "CREATE INDEX ix_shot_album ON shot (album_id)",
            "ALTER TABLE letter ADD COLUMN album_id BIGINT",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0019;

impl MigrationName for M0019 {
    fn name(&self) -> &str {
        "m0019_saytdagi_kurs"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0019 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        // Yangilanish paytida eski nusxa ham kurs qo'shadi: unga bazaning o'zi qiymat beradi.
        let sql = "ALTER TABLE course ADD COLUMN on_site BOOLEAN NOT NULL DEFAULT TRUE";
        m.get_connection().execute_unprepared(sql).await?;
        Ok(())
    }
}

struct M0018;

impl MigrationName for M0018 {
    fn name(&self) -> &str {
        "m0018_sayt"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0018 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let site = Table::create()
            .table("site_lead")
            .col(id())
            .col(string("site_id").unique_key())
            .col(big_integer("lead_id"))
            .col(timestamp_with_time_zone("at"))
            .foreign_key(&mut link("lead_id", "lead"))
            .to_owned();
        m.create_table(site).await
    }
}

struct M0017;

impl MigrationName for M0017 {
    fn name(&self) -> &str {
        "m0017_formalar"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0017 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let form = Table::create()
            .table("form")
            .col(id())
            .col(string("slug").unique_key())
            .col(text("body"))
            .col(big_integer_null("branch_id"))
            .col(big_integer("author_id"))
            .col(big_integer("views"))
            .col(timestamp_with_time_zone("created_at"))
            .col(timestamp_with_time_zone_null("archived_at"))
            .foreign_key(&mut link("branch_id", "branch"))
            .foreign_key(&mut link("author_id", "staff"))
            .to_owned();
        let sent = Table::create()
            .table("form_sent")
            .col(id())
            .col(big_integer("form_id"))
            .col(big_integer("lead_id"))
            .col(string("ad"))
            .col(text("answers"))
            .col(timestamp_with_time_zone("at"))
            .foreign_key(&mut link("form_id", "form"))
            .foreign_key(&mut link("lead_id", "lead"))
            .to_owned();
        m.create_table(form).await?;
        m.create_table(sent).await?;
        for sql in [
            "CREATE INDEX ix_form_sent_form ON form_sent (form_id)",
            "CREATE INDEX ix_form_sent_lead ON form_sent (lead_id)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0016;

impl MigrationName for M0016 {
    fn name(&self) -> &str {
        "m0016_lid_izoh"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0016 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        for sql in [
            "ALTER TABLE lead_event ADD COLUMN pinned BOOLEAN NOT NULL DEFAULT FALSE",
            "ALTER TABLE lead_event ADD COLUMN was TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE lead_event ADD COLUMN archived_at TIMESTAMP WITH TIME ZONE",
            "ALTER TABLE lead ADD COLUMN merged_to BIGINT",
            "CREATE INDEX ix_lead_merged ON lead (merged_to)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0015;

impl MigrationName for M0015 {
    fn name(&self) -> &str {
        "m0015_lidlar"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0015 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let lead = Table::create()
            .table("lead")
            .col(id())
            .col(string("name"))
            .col(string("phone"))
            .col(string("parent_name"))
            .col(string_null("parent_phone"))
            .col(big_integer_null("course_id"))
            .col(big_integer_null("branch_id"))
            .col(big_integer("source_id"))
            .col(big_integer("stage_id"))
            .col(big_integer_null("reject_id"))
            .col(big_integer_null("staff_id"))
            .col(big_integer_null("student_id"))
            .col(string("tags"))
            .col(text("note"))
            .col(timestamp_with_time_zone("stage_at"))
            .col(timestamp_with_time_zone("created_at"))
            .col(timestamp_with_time_zone_null("archived_at"))
            .foreign_key(&mut link("course_id", "course"))
            .foreign_key(&mut link("branch_id", "branch"))
            .foreign_key(&mut link("source_id", "list_item"))
            .foreign_key(&mut link("stage_id", "list_item"))
            .foreign_key(&mut link("reject_id", "list_item"))
            .foreign_key(&mut link("staff_id", "staff"))
            .foreign_key(&mut link("student_id", "student"))
            .to_owned();
        let event = Table::create()
            .table("lead_event")
            .col(id())
            .col(big_integer("lead_id"))
            .col(string("kind"))
            .col(text("text"))
            .col(big_integer_null("from_stage"))
            .col(big_integer_null("to_stage"))
            .col(big_integer_null("result_id"))
            .col(big_integer("staff_id"))
            .col(string("who"))
            .col(timestamp_with_time_zone("at"))
            .foreign_key(&mut link("lead_id", "lead"))
            .foreign_key(&mut link("staff_id", "staff"))
            .to_owned();
        m.create_table(lead).await?;
        m.create_table(event).await?;
        for sql in [
            "CREATE INDEX ix_lead_stage ON lead (stage_id, stage_at)",
            "CREATE INDEX ix_lead_phone ON lead (phone)",
            "CREATE INDEX ix_lead_student ON lead (student_id)",
            "CREATE INDEX ix_lead_event ON lead_event (lead_id, id)",
            "ALTER TABLE todo ADD COLUMN lead_id BIGINT",
            "CREATE INDEX ix_todo_lead ON todo (lead_id)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

struct M0014;

impl MigrationName for M0014 {
    fn name(&self) -> &str {
        "m0014_maosh"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for M0014 {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table("wage")
                .col(id())
                .col(big_integer("staff_id"))
                .col(date("month"))
                .col(string("kind"))
                .col(big_integer("value"))
                .col(big_integer("lessons"))
                .col(big_integer("money"))
                .col(big_integer("amount"))
                .col(big_integer("extra"))
                .col(text("note"))
                .col(string("who"))
                .col(timestamp_with_time_zone("at"))
                .foreign_key(&mut link("staff_id", "staff"))
                .to_owned(),
        )
        .await?;
        for sql in [
            "CREATE UNIQUE INDEX ux_wage_month ON wage (staff_id, month)",
            "ALTER TABLE staff ADD COLUMN pay_kind text",
            "ALTER TABLE staff ADD COLUMN pay_value BIGINT NOT NULL DEFAULT 0",
            "ALTER TABLE receipt ADD COLUMN teacher_id BIGINT",
            "ALTER TABLE expense ADD COLUMN paid_to BIGINT",
            "ALTER TABLE expense ADD COLUMN paid_month DATE",
            "CREATE INDEX ix_expense_paid ON expense (paid_to, paid_month)",
        ] {
            m.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}
