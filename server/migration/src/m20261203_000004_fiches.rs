//! Records: the rating and the review of a title, and whether it was watched
//! (docs/conception/04-donnees.md, "Fiches").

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
                    .table(Fiches::Table)
                    .if_not_exists()
                    .col(string_len(Fiches::Id, ID_LEN).primary_key())
                    .col(string_len(Fiches::TitleId, ID_LEN))
                    // Rating out of 10, doubled: 7.5 is stored as 15. Empty: not rated yet.
                    .col(integer_null(Fiches::RatingHalf))
                    .col(text_null(Fiches::Review))
                    .col(string_len(Fiches::WatchStatus, 16))
                    .col(date_time_null(Fiches::WatchedAt))
                    .col(integer_null(Fiches::EpisodesWatched))
                    .col(string_len(Fiches::Source, 16))
                    .col(string_len_null(Fiches::JellyfinItemId, 64))
                    .col(date_time(Fiches::CreatedAt))
                    .col(date_time(Fiches::UpdatedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_fiches_title")
                            .from(Fiches::Table, Fiches::TitleId)
                            .to(Titles::Table, Titles::Id),
                    )
                    .to_owned(),
            )
            .await?;
        // One record per title.
        manager
            .create_index(
                Index::create()
                    .name("idx_fiches_title")
                    .table(Fiches::Table)
                    .col(Fiches::TitleId)
                    .unique()
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_fiches_updated_at")
                    .table(Fiches::Table)
                    .col(Fiches::UpdatedAt)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Fiches::Table).if_exists().to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum Fiches {
    Table,
    Id,
    TitleId,
    RatingHalf,
    Review,
    WatchStatus,
    WatchedAt,
    EpisodesWatched,
    Source,
    JellyfinItemId,
    CreatedAt,
    UpdatedAt,
}

/// Created by an earlier migration.
#[derive(DeriveIden)]
enum Titles {
    Table,
    Id,
}
