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
