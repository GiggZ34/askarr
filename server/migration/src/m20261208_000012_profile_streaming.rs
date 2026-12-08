//! The streaming platforms a person subscribes to, each in its country, and the country
//! they watch from (docs/conception/01-produit.md, "Mes abonnements").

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
                    .table(ProfileStreaming::Table)
                    .if_not_exists()
                    .col(string_len(ProfileStreaming::ProfileId, ID_LEN).primary_key())
                    // Two-letter code; none: the country of the server's TMDB settings.
                    .col(string_len_null(ProfileStreaming::Country, 2))
                    .col(boolean(ProfileStreaming::OnlyMine))
                    // Platform and country pairs, as JSON text.
                    .col(text(ProfileStreaming::Subscriptions))
                    .col(date_time(ProfileStreaming::UpdatedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_profile_streaming_profile")
                            .from(ProfileStreaming::Table, ProfileStreaming::ProfileId)
                            .to(Profiles::Table, Profiles::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(ProfileStreaming::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum ProfileStreaming {
    Table,
    ProfileId,
    Country,
    OnlyMine,
    Subscriptions,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum Profiles {
    Table,
    Id,
}
