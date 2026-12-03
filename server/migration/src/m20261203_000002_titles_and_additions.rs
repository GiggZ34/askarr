//! Titles (local copy of the titles Askarr acted on), the TMDB cache and the journal of
//! additions (docs/conception/04-donnees.md, "Titres" and "Propositions et ajouts").

use sea_orm_migration::{prelude::*, schema::*};

/// UUID v7 rendered as text.
const ID_LEN: u32 = 36;
/// Hex-encoded SHA-256 of a TMDB path and its parameters.
const CACHE_KEY_LEN: u32 = 64;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Titles::Table)
                    .if_not_exists()
                    .col(string_len(Titles::Id, ID_LEN).primary_key())
                    .col(string_len(Titles::MediaType, 8))
                    .col(integer(Titles::TmdbId))
                    .col(integer_null(Titles::TvdbId))
                    .col(string_len_null(Titles::ImdbId, 16))
                    .col(text(Titles::Title))
                    .col(text_null(Titles::OriginalTitle))
                    .col(integer_null(Titles::Year))
                    .col(boolean(Titles::IsAnime))
                    // A JSON list. No default: MySQL refuses one on a text column.
                    .col(text(Titles::Genres))
                    .col(integer_null(Titles::RuntimeMinutes))
                    .col(integer_null(Titles::Seasons))
                    .col(integer_null(Titles::Episodes))
                    .col(double_null(Titles::TmdbRating))
                    .col(string_len_null(Titles::PosterPath, 255))
                    .col(text_null(Titles::Overview))
                    .col(date_time(Titles::FetchedAt))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_titles_media_type_tmdb_id")
                    .table(Titles::Table)
                    .col(Titles::MediaType)
                    .col(Titles::TmdbId)
                    .unique()
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(TmdbCache::Table)
                    .if_not_exists()
                    .col(string_len(TmdbCache::Key, CACHE_KEY_LEN).primary_key())
                    .col(text(TmdbCache::Body))
                    .col(date_time(TmdbCache::ExpiresAt))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Additions::Table)
                    .if_not_exists()
                    .col(string_len(Additions::Id, ID_LEN).primary_key())
                    .col(string_len(Additions::TitleId, ID_LEN))
                    // Set by step 3, when proposals exist. Empty for an addition by hand.
                    .col(string_len_null(Additions::ProposalId, ID_LEN))
                    .col(string_len(Additions::Service, 16))
                    .col(integer_null(Additions::ServiceId))
                    .col(string_len(Additions::Outcome, 16))
                    .col(string_len_null(Additions::ErrorCode, 64))
                    .col(date_time(Additions::CreatedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_additions_title")
                            .from(Additions::Table, Additions::TitleId)
                            .to(Titles::Table, Titles::Id),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_additions_created_at")
                    .table(Additions::Table)
                    .col(Additions::CreatedAt)
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in [
            Additions::Table.into_iden(),
            TmdbCache::Table.into_iden(),
            Titles::Table.into_iden(),
        ] {
            manager
                .drop_table(Table::drop().table(table).if_exists().to_owned())
                .await?;
        }
        Ok(())
    }
}

#[derive(DeriveIden)]
enum Titles {
    Table,
    Id,
    MediaType,
    TmdbId,
    TvdbId,
    ImdbId,
    Title,
    OriginalTitle,
    Year,
    IsAnime,
    Genres,
    RuntimeMinutes,
    Seasons,
    Episodes,
    TmdbRating,
    PosterPath,
    Overview,
    FetchedAt,
}

#[derive(DeriveIden)]
enum TmdbCache {
    Table,
    Key,
    Body,
    ExpiresAt,
}

#[derive(DeriveIden)]
enum Additions {
    Table,
    Id,
    TitleId,
    ProposalId,
    Service,
    ServiceId,
    Outcome,
    ErrorCode,
    CreatedAt,
}
