//! The titles a person keeps to watch, on a streaming platform or elsewhere
//! (docs/conception/01-produit.md, "À regarder").

use sea_orm_migration::{prelude::*, schema::*};

/// UUID v7 rendered as text.
const ID_LEN: u32 = 36;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Watchlist::Table)
                    .if_not_exists()
                    .col(string_len(Watchlist::ProfileId, ID_LEN))
                    .col(string_len(Watchlist::TitleId, ID_LEN))
                    .col(date_time(Watchlist::CreatedAt))
                    .primary_key(Index::create().col(Watchlist::ProfileId).col(Watchlist::TitleId))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_watchlist_profile")
                            .from(Watchlist::Table, Watchlist::ProfileId)
                            .to(Profiles::Table, Profiles::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_watchlist_title")
                            .from(Watchlist::Table, Watchlist::TitleId)
                            .to(Titles::Table, Titles::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Watchlist::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum Watchlist {
    Table,
    ProfileId,
    TitleId,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Profiles {
    Table,
    Id,
}

#[derive(DeriveIden)]
enum Titles {
    Table,
    Id,
}
