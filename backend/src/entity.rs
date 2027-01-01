//! Jadvallar. Mantiq shu yerda emas, o'z modulida.
macro_rules! no_relations {
    () => {
        #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
        pub enum Relation {}
        impl ActiveModelBehavior for ActiveModel {}
    };
}

/// Odam: telefon va parol. Bitta odamda bir nechta profil bo'lishi mumkin (xodim, keyin ota-ona).
pub mod account {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "account")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        /// 9 raqam, +998 siz
        #[sea_orm(unique)]
        pub phone: String,
        #[sea_orm(unique)]
        pub telegram_id: Option<i64>,
        pub password_hash: Option<String>,
        /// Parolni boshqa odam qo'ygan: egasi birinchi kirishda almashtiradi.
        pub must_change: bool,
        pub created_at: DateTimeUtc,
    }
    no_relations!();
}

pub mod session {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "session")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub account_id: i64,
        pub login_id: i64,
        /// Kalitning o'zi emas, SHA-256 xeshi.
        #[sea_orm(unique)]
        pub token_hash: String,
        pub seen_at: DateTimeUtc,
        pub expires_at: DateTimeUtc,
        pub ended_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

/// Har bir kirish urinishi, muvaffaqiyatsizi ham.
pub mod login {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "login")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub at: DateTimeUtc,
        pub phone: String,
        pub account_id: Option<i64>,
        pub ok: bool,
        /// parol | cheklov (urinishlar tugagan)
        pub how: String,
        pub ip: String,
        pub agent: String,
        pub device: Option<String>,
        pub new_device: bool,
    }
    no_relations!();
}

pub mod role {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "role")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        /// owner | teacher: dastur mantig'i bog'langan rollar.
        #[sea_orm(unique)]
        pub key: Option<String>,
        pub name: String,
        pub note: String,
        /// JSON: {"lidlar": 2}
        pub can: String,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

pub mod staff {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "staff")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        #[sea_orm(unique)]
        pub account_id: i64,
        pub role_id: i64,
        /// Bo'sh: hamma filial.
        pub branch_id: Option<i64>,
        pub name: String,
        pub created_at: DateTimeUtc,
        pub archived_at: Option<DateTimeUtc>,
        /// Maosh turi va stavkasi: so'm yoki foiz
        pub pay_kind: Option<super::wage::Pay>,
        pub pay_value: i64,
        /// O'qituvchi lavhalarni ota-onalarga o'zi yubora oladi
        pub shares: bool,
    }
    no_relations!();
}

pub mod branch {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "branch")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        pub address: String,
        pub map_url: String,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

/// Sozlanadigan ro'yxatlar: lid bosqichlari, manbalar, to'lov turlari va boshqalar.
pub mod list_item {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "list_item")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub list: String,
        /// Dastur mantig'i bog'langan element: nomi va rangi o'zgaradi, arxivlanmaydi.
        pub key: Option<String>,
        pub name: String,
        pub color: Option<String>,
        /// Bosqichda necha kun, chegirma necha foiz.
        pub value: Option<i32>,
        pub position: i32,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

pub mod setting {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "setting")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub key: String,
        pub value: String,
    }
    no_relations!();
}

/// Faqat qo'shiladi: bazadagi trigger o'zgartirish va o'chirishni rad etadi.
pub mod audit {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "audit")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub at: DateTimeUtc,
        /// Bo'sh: serverdagi buyruq.
        pub staff_id: Option<i64>,
        pub who: String,
        /// add | edit | archive | restore
        pub kind: String,
        pub what: String,
        /// JSON: ["Ismi: A → B"]
        pub changes: String,
    }
    no_relations!();
}

/// O'qitiladigan fan: narxi yangi guruhga taklif qilinadi.
pub mod course {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "course")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        pub note: String,
        pub price: Option<i64>,
        /// hopeschool.uz saytida ko'rinadi
        pub on_site: bool,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

/// Filialdagi xona.
pub mod room {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "room")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub branch_id: i64,
        pub name: String,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

/// Shu kunlari dars bo'lmaydi, ikkala chekkasi ham kiradi.
pub mod holiday {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "holiday")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        pub from_day: Date,
        pub to_day: Date,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

/// Guruh. Dars vaqti `group_plan` da: jadval o'zgarsa, eski darslar joyida qoladi.
pub mod study_group {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "study_group")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        pub course_id: Option<i64>,
        pub branch_id: i64,
        /// Xodim (staff): odatda o'qituvchi rolida.
        pub teacher_id: i64,
        pub color: String,
        /// Oyiga, butun so'mda
        pub price: i64,
        pub capacity: i32,
        /// Baho necha balli: 5, 10, 100 yoki o'qituvchi tanlagani
        pub scale: i32,
        pub created_at: DateTimeUtc,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

/// Guruhning `from_day` dan keyingi versiyagacha amal qiladigan jadvali.
pub mod group_plan {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "group_plan")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub group_id: i64,
        pub from_day: Date,
        /// "135": dushanba, chorshanba, juma
        pub days: String,
        pub start: String,
        pub end: String,
        pub room_id: i64,
    }
    no_relations!();
}

/// Bitta ko'chirilgan dars: `from_day` dagi dars `to_day` kuni o'tadi.
/// Bekor qilingan yoki jadvaldan tashqari qo'yilgan bitta dars.
pub mod lesson_change {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "lesson_change")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub group_id: i64,
        pub day: Date,
        /// Qo'shimcha dars. Aks holda shu kungi dars bekor qilingan
        pub extra: bool,
        /// Bekor qilinganda: darsning o'sha paytdagi vaqti va xonasi
        pub start: String,
        pub end: String,
        pub room_id: i64,
        pub reason: String,
        pub who: String,
        pub at: DateTimeUtc,
        /// Dars tiklangan yoki qo'shimcha dars olib tashlangan
        pub cancelled_at: Option<DateTimeUtc>,
    }
    no_relations!();
}
pub mod lesson_move {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "lesson_move")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub group_id: i64,
        pub from_day: Date,
        pub to_day: Date,
        pub start: String,
        pub end: String,
        pub room_id: i64,
        pub reason: String,
        pub who: String,
        pub at: DateTimeUtc,
        pub cancelled_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

/// O'quvchi. Raqam takrorlanishi mumkin: aka-uka bitta telefon bilan yuradi.
pub mod student {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "student")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        /// 9 raqam. O'ziniki yoki ota-onasiniki albatta bor
        pub phone: Option<String>,
        pub parent_name: String,
        pub parent_phone: Option<String>,
        pub created_at: DateTimeUtc,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

/// Asosiy ota-ona raqamidan tashqari yaqinlari: bobo, buvi, aka, opa. Ota-ona bilan bir xil huquqda.
pub mod relative {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "relative")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub student_id: i64,
        /// Kimi: "Buvisi", "Akasi Jasur"
        pub name: String,
        pub phone: String,
    }
    no_relations!();
}
pub mod student_note {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "student_note")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub student_id: i64,
        pub at: DateTimeUtc,
        pub who: String,
        pub text: String,
        /// Dars qoldirgani bo'yicha bog'lanish bo'lsa, qaysi o'qishi
        pub enroll_id: Option<i64>,
    }
    no_relations!();
}

/// O'quvchining guruhdagi o'qishi. `to_day` bo'sh: hozir o'qiyapti, aks holda oxirgi kuni.
pub mod enroll {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "enroll")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub student_id: i64,
        pub group_id: i64,
        pub from_day: Date,
        pub to_day: Option<Date>,
        pub trial: bool,
        /// Sinovdan qabul qilingan kun: undan oldingi darslar bepul.
        pub paid_from: Option<Date>,
        /// Daftardan ko'chirilgan eski qarz, butun so'mda
        pub opening_debt: i64,
        /// student | group: arxivlash yopgan, qaytarilsa davom etadi.
        pub closed_by: Option<String>,
        pub who: String,
    }
    no_relations!();
}

/// O'tilgan dars: birinchi belgi, baho yoki vazifada ochiladi. Vaqti, xonasi va o'qituvchisi o'sha paytdagidek qoladi.
pub mod lesson {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "lesson")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub group_id: i64,
        pub day: Date,
        pub start: String,
        pub end: String,
        pub room_id: i64,
        pub teacher_id: i64,
        pub homework: String,
    }
    no_relations!();
}

/// Bitta o'quvchining bitta darsdagi davomati, bahosi va ota-onasiga izoh.
/// Bot qayergacha yuborgani va ochgan topic'lari.
pub mod bot_state {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "bot_state")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub key: String,
        pub value: i64,
    }
    no_relations!();
}
/// Botga ulangan Telegram profili. Kimligi telefon raqamidan bilinadi, bitta raqamga bir nechta profil ulanadi.
pub mod chat {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "chat")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub telegram_id: i64,
        pub phone: String,
        pub linked_at: DateTimeUtc,
        /// Odam botni to'xtatgan
        pub off_at: Option<DateTimeUtc>,
    }
    no_relations!();
}
/// Dars oldidan eslatma ketgani: bir darsga bir marta.
pub mod reminder {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "reminder")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub telegram_id: i64,
        pub group_id: i64,
        pub day: Date,
        /// Dars ko'chirilsa, yangi vaqti uchun yana boradi
        pub start: String,
    }
    no_relations!();
}
/// Botdan boradigan xabar: bitta odamga, bitta dars haqida.
pub mod message {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "message")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub telegram_id: i64,
        /// davomat | dars
        pub kind: String,
        pub lesson_id: i64,
        pub enroll_id: i64,
        /// Yuborish vaqti, millisekund
        pub due: i64,
        /// Oxirgi yuborilgani: o'zgarmagan bo'lsa takror bormaydi
        pub last: String,
        pub sent_at: Option<DateTimeUtc>,
        /// Telegram olmagan bo'lsa, sababi
        pub error: String,
    }
    no_relations!();
}
/// Xodim yozgan xabar. Kimga ketgani `letter_to`da.
pub mod todo {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "todo")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        /// Kimga
        pub staff_id: i64,
        pub author_id: i64,
        /// Lid kartasidan qo'yilgan bo'lsa
        pub lead_id: Option<i64>,
        pub text: String,
        pub repeat: crate::todo::Repeat,
        /// Birinchi navbat: takrorlanish shundan sanaladi
        pub start_at: DateTimeUtc,
        /// Botdan yuboriladigan vaqt
        pub next_at: Option<DateTimeUtc>,
        /// Eslatilgan, hali bajarilmagan navbat
        pub due_at: Option<DateTimeUtc>,
        pub done_at: Option<DateTimeUtc>,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}
/// Ariza qoldirgan odam, o'quvchi bo'lguncha.
pub mod lead {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "lead")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
        pub phone: String,
        pub parent_name: String,
        pub parent_phone: Option<String>,
        pub course_id: Option<i64>,
        pub branch_id: Option<i64>,
        pub source_id: i64,
        pub stage_id: i64,
        pub reject_id: Option<i64>,
        /// Mas'ul
        pub staff_id: Option<i64>,
        /// Sinovga yozilganda ochilgan karta
        pub student_id: Option<i64>,
        /// ",3,7,"
        pub tags: String,
        pub note: String,
        pub stage_at: DateTimeUtc,
        pub created_at: DateTimeUtc,
        pub archived_at: Option<DateTimeUtc>,
        /// Boshqa lidga birlashtirilgan bo'lsa, o'shaning raqami
        pub merged_to: Option<i64>,
    }
    no_relations!();
}
/// Ariza formasi. Savollari va qoidalari `body` ichida, JSON (`form::FormDef`).
pub mod form {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "form")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub slug: String,
        pub body: String,
        pub branch_id: Option<i64>,
        pub author_id: i64,
        pub views: i64,
        pub created_at: DateTimeUtc,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}
/// Bitta to'ldirilgan forma. Javoblari JSON (`form::Told`).
pub mod form_sent {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "form_sent")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub form_id: i64,
        pub lead_id: i64,
        /// Havoladagi reklama nomi
        pub ad: String,
        pub answers: String,
        pub at: DateTimeUtc,
    }
    no_relations!();
}
/// Saytdan olingan arizalar: qayta kelsa, ikkinchi marta yozilmaydi.
pub mod site_lead {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "site_lead")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        /// Saytdagi raqami va vaqti: «17-1766650000»
        pub site_id: String,
        pub lead_id: i64,
        pub at: DateTimeUtc,
    }
    no_relations!();
}
/// Lid tarixi. Yozuv o'chmaydi, izohning oldingi matni ham saqlanadi.
pub mod lead_event {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "lead_event")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub lead_id: i64,
        pub kind: crate::lead::What,
        pub text: String,
        pub from_stage: Option<i64>,
        pub to_stage: Option<i64>,
        pub result_id: Option<i64>,
        pub staff_id: i64,
        pub who: String,
        pub at: DateTimeUtc,
        /// Tepaga qadalgan
        pub pinned: bool,
        /// Tahrirdan oldingi matnlari, JSON ro'yxat
        pub was: String,
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}
/// Bir darsning lavhalari. Yuborilgach o'zgarmaydi.
pub mod album {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "album")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub group_id: i64,
        pub day: Date,
        pub who: String,
        pub note: String,
        pub sent_at: Option<DateTimeUtc>,
        /// "Saqlash" bosilgan. Keyin o'zgarsa, bo'shaydi
        pub saved_at: Option<DateTimeUtc>,
        /// Administratorga hali aytilmagan
        pub tell: bool,
    }
    no_relations!();
}
pub mod shot {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "shot")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub album_id: i64,
        pub video: bool,
        pub size: i32,
        pub width: i32,
        pub height: i32,
        pub secs: i32,
        /// Telegram bergan raqam, guruhga yuklangach yoziladi
        pub file_id: Option<String>,
        /// Kichik ko'rinishi: bot 20 MB dan katta faylni qaytarib ololmaydi
        pub thumb_id: String,
        pub error: String,
        pub at: DateTimeUtc,
    }
    no_relations!();
}
/// Fayl bo'laklari: Telegram'ga yuklanguncha turadi.
pub mod shot_part {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "shot_part")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub shot_id: i64,
        /// 0: video muqovasi, 1 dan boshlab faylning o'zi
        #[sea_orm(primary_key, auto_increment = false)]
        pub n: i32,
        #[sea_orm(column_type = "Blob")]
        pub bytes: Vec<u8>,
    }
    no_relations!();
}
pub mod letter {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "letter")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub staff_id: i64,
        /// Yozgan xodimning filiali
        pub branch_id: Option<i64>,
        pub who: String,
        /// Kimga: guruhlar nomi yoki o'quvchi ismi
        pub title: String,
        pub text: String,
        /// Botga ulanmagani uchun yetmagan o'quvchilar soni
        pub missed: i32,
        pub at: DateTimeUtc,
        /// Dars lavhalari bilan ketadigan xabar
        pub album_id: Option<i64>,
    }
    no_relations!();
}
pub mod letter_to {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "letter_to")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub letter_id: i64,
        pub telegram_id: i64,
        /// Farzandlari yoki o'zining ismi
        pub names: String,
        pub parent: bool,
        pub sent_at: Option<DateTimeUtc>,
        /// Telegram olmagan bo'lsa, sababi
        pub error: String,
        pub reply: String,
        pub replied_at: Option<DateTimeUtc>,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {
        #[sea_orm(
            belongs_to = "super::letter::Entity",
            from = "Column::LetterId",
            to = "super::letter::Column::Id"
        )]
        Letter,
    }
    impl Related<super::letter::Entity> for Entity {
        fn to() -> RelationDef {
            Relation::Letter.def()
        }
    }
    impl ActiveModelBehavior for ActiveModel {}
}
pub mod photo {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "photo")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub lesson_id: i64,
        pub who: String,
        pub at: DateTimeUtc,
        /// JPEG, serverda qayta yozilgan
        /// Telegram'ga yuklangach bo'shaydi
        #[sea_orm(column_type = "Blob")]
        pub bytes: Vec<u8>,
        /// Telegram bergan raqam. Bo'sh matn: Telegram bu rasmni olmagan
        pub file_id: Option<String>,
    }
    no_relations!();
}
pub mod mark {
    use sea_orm::entity::prelude::*;
    use serde::{Deserialize, Serialize};
    use utoipa::ToSchema;
    #[derive(
        Clone,
        Copy,
        Debug,
        PartialEq,
        Eq,
        EnumIter,
        DeriveActiveEnum,
        Serialize,
        Deserialize,
        ToSchema,
    )]
    #[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
    #[serde(rename_all = "lowercase")]
    pub enum Came {
        #[sea_orm(string_value = "keldi")]
        Keldi,
        #[sea_orm(string_value = "kechikdi")]
        Kechikdi,
        #[sea_orm(string_value = "kelmadi")]
        Kelmadi,
    }
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "mark")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub lesson_id: i64,
        pub enroll_id: i64,
        /// Dars kuni
        pub day: Date,
        /// Bo'sh: hali belgilanmagan
        pub came: Option<Came>,
        /// Kelmagani sababi. Yozilmasa sababsiz
        pub reason: String,
        pub points: Option<i32>,
        /// Necha balldan: guruhda tizim almashsa ham eski baho ma'nosini yo'qotmaydi
        pub out_of: Option<i32>,
        /// Faqat ota-ona va xodimlar ko'radi
        pub remark: String,
        pub who: String,
        pub at: DateTimeUtc,
    }
    no_relations!();
}

/// O'quvchining bitta guruhdagi bir oylik puli. O'tgan oyniki o'zgarmaydi.
pub mod charge {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "charge")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub student_id: i64,
        pub group_id: i64,
        /// Oyning birinchi kuni
        pub month: Date,
        /// O'sha paytdagi to'liq oy narxi
        pub price: i64,
        /// Oydagi `of_lessons` darsdan nechtasi uchun to'laydi
        pub lessons: i32,
        pub of_lessons: i32,
        /// Chegirma ayrilgani
        pub amount: i64,
        /// Chegirma tufayli necha so'm kamaygani
        pub discount: i64,
        /// Oxirgi to'lov kuni, ertasidan qarz
        pub due: Date,
    }
    no_relations!();
}

/// Oylik to'lovdan chegirma. Bitta o'quvchi va guruhda oylari ustma-ust tushmaydi.
pub mod discount {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "discount")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub student_id: i64,
        pub group_id: i64,
        pub kind_id: i64,
        /// Foizda, aks holda `value` so'mda
        pub percent: bool,
        pub value: i64,
        /// Birinchi va oxirgi oyining birinchi kuni
        pub from_month: Date,
        pub to_month: Option<Date>,
        pub note: String,
        pub who: String,
        pub at: DateTimeUtc,
        /// Xato berilgan
        pub archived_at: Option<DateTimeUtc>,
    }
    no_relations!();
}

/// O'qish vaqtincha to'xtagan kunlar: joyi saqlanadi, davomat va pul yozilmaydi.
pub mod wage {
    use sea_orm::entity::prelude::*;
    use serde::{Deserialize, Serialize};
    use utoipa::ToSchema;
    #[derive(
        Clone,
        Copy,
        Debug,
        PartialEq,
        Eq,
        EnumIter,
        DeriveActiveEnum,
        Serialize,
        Deserialize,
        ToSchema,
    )]
    #[sea_orm(rs_type = "String", db_type = "String(StringLen::None)")]
    #[serde(rename_all = "lowercase")]
    pub enum Pay {
        /// Oyiga qat'iy
        #[sea_orm(string_value = "fixed")]
        Fixed,
        /// Har o'tgan darsiga
        #[sea_orm(string_value = "lesson")]
        Lesson,
        /// Guruhlariga tushgan puldan foiz
        #[sea_orm(string_value = "percent")]
        Percent,
    }
    /// Yopilgan oy: keyingi o'zgarishlar unga tegmaydi.
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "wage")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub staff_id: i64,
        /// Oyning birinchi kuni
        pub month: Date,
        pub kind: Pay,
        pub value: i64,
        pub lessons: i64,
        pub money: i64,
        pub amount: i64,
        /// Mukofot yoki ushlab qolingan (manfiy)
        pub extra: i64,
        pub note: String,
        pub who: String,
        pub at: DateTimeUtc,
    }
    no_relations!();
}
pub mod expense {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "expense")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        /// Bo'sh: umumiy
        pub branch_id: Option<i64>,
        /// list_item, `costs`
        pub kind_id: i64,
        pub amount: i64,
        /// Filial kassasidan berilgan
        pub cash: bool,
        pub day: Date,
        pub note: String,
        /// Maosh bo'lsa: kimga va qaysi oy uchun
        pub paid_to: Option<i64>,
        pub paid_month: Option<Date>,
        /// Qaysi yozuvni bekor qiladi: summasi ayiriladi
        #[sea_orm(unique)]
        pub reverses_id: Option<i64>,
        #[sea_orm(unique)]
        pub key: String,
        pub staff_id: i64,
        pub who: String,
        pub at: DateTimeUtc,
    }
    no_relations!();
}
pub mod till_close {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "till_close")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub branch_id: i64,
        pub day: Date,
        pub opening: i64,
        pub income: i64,
        pub outgo: i64,
        pub counted: i64,
        pub handed: i64,
        pub diff: i64,
        pub note: String,
        /// Shu raqamgacha bo'lgan to'lovlar hisobga olingan
        pub receipt_upto: i64,
        pub spent: i64,
        /// Xarajatlar uchun ham shunday belgi
        pub expense_upto: i64,
        pub staff_id: i64,
        pub who: String,
        pub at: DateTimeUtc,
    }
    no_relations!();
}
pub mod pause {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "pause")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub enroll_id: i64,
        pub kind_id: i64,
        pub from_day: Date,
        /// Oxirgi kuni
        pub to_day: Date,
        pub who: String,
        pub at: DateTimeUtc,
    }
    no_relations!();
}

/// Olingan yoki qaytarilgan pul. O'zgarmaydi va o'chirilmaydi: xatosi teskari yozuv bilan tuzatiladi.
pub mod receipt {
    use sea_orm::entity::prelude::*;
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "receipt")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub student_id: i64,
        pub group_id: i64,
        pub branch_id: i64,
        /// Pul tushgan paytdagi o'qituvchi: foizi shuniki. Bo'sh: guruhning hozirgisi
        pub teacher_id: Option<i64>,
        /// list_item, `methods`
        pub method_id: i64,
        /// Doim musbat, yo'nalishi `back` da
        pub amount: i64,
        /// Pul markazdan chiqqan
        pub back: bool,
        /// Qaysi yozuvni bekor qiladi. Bittasi faqat bir marta bekor bo'ladi
        #[sea_orm(unique)]
        pub reverses_id: Option<i64>,
        pub day: Date,
        pub note: String,
        /// Tugma ikki marta bosilsa ham bitta yozuv
        #[sea_orm(unique)]
        pub key: String,
        pub staff_id: i64,
        pub who: String,
        pub at: DateTimeUtc,
    }
    no_relations!();
}
