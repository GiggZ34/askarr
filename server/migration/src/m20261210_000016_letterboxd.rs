//! The Letterboxd accounts each profile follows, and the reviews read from their public
//! feeds: what the agent is told of a film by the cinephiles a person follows.

use sea_orm_migration::{prelude::*, schema::*};

/// UUID v7 rendered as text.
const ID_LEN: u32 = 36;
/// Letterboxd usernames are short; this leaves room.
const USERNAME_LEN: u32 = 64;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(LetterboxdFollows::Table)
                    .if_not_exists()
                    .col(string_len(LetterboxdFollows::ProfileId, ID_LEN))
                    .col(string_len(LetterboxdFollows::Username, USERNAME_LEN))
                    .col(date_time(LetterboxdFollows::CreatedAt))
                    .primary_key(
                        Index::create()
                            .col(LetterboxdFollows::ProfileId)
                            .col(LetterboxdFollows::Username),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_letterboxd_follows_profile")
                            .from(LetterboxdFollows::Table, LetterboxdFollows::ProfileId)
                            .to(Profiles::Table, Profiles::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_table(
                Table::create()
                    .table(LetterboxdReviews::Table)
                    .if_not_exists()
                    // The feed's own id of the review: `letterboxd-review-…`.
                    .col(string_len(LetterboxdReviews::Guid, 128).primary_key())
                    .col(string_len(LetterboxdReviews::Username, USERNAME_LEN))
                    .col(integer(LetterboxdReviews::TmdbId))
                    .col(string_len(LetterboxdReviews::FilmTitle, 500))
                    .col(integer_null(LetterboxdReviews::FilmYear))
                    // Out of 10: Letterboxd's half stars, doubled.
                    .col(integer_null(LetterboxdReviews::Rating))
                    .col(text(LetterboxdReviews::Text))
                    .col(string_len(LetterboxdReviews::Link, 500))
                    .col(date_time(LetterboxdReviews::PublishedAt))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_letterboxd_reviews_film")
                    .table(LetterboxdReviews::Table)
                    .col(LetterboxdReviews::TmdbId)
                    .col(LetterboxdReviews::Username)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(LetterboxdReviews::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(LetterboxdFollows::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum LetterboxdFollows {
    Table,
    ProfileId,
    Username,
    CreatedAt,
}

#[derive(DeriveIden)]
enum LetterboxdReviews {
    Table,
    Guid,
    Username,
    TmdbId,
    FilmTitle,
    FilmYear,
    Rating,
    Text,
    Link,
    PublishedAt,
}

#[derive(DeriveIden)]
enum Profiles {
    Table,
    Id,
}
