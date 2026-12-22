//! Qoida: migratsiya faqat qo'shadi (jadval, ustun, indeks). Deploy paytida
//! eski va yangi kod bitta bazada ishlaydi, SQLite esa ustunni o'zgartira olmaydi.
use sea_orm_migration::{prelude::*, schema::*};

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![Box::new(M0001)]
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
