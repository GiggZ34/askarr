//! When a title still to come comes out, and where: kept with the local copy of a title,
//! so that a proposal can say it (docs/conception/01-produit.md, "Sorties à venir").

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Titles::Table)
                    // JSON text: the date, the kind of release, the platform, the season.
                    .add_column(text_null(Titles::Upcoming))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Titles::Table)
                    .drop_column(Titles::Upcoming)
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum Titles {
    Table,
    Upcoming,
}
