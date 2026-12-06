//! What a person states of their own taste, on top of what their ratings say: a few
//! words, genres they like and avoid, what they watch, who watches with them, and how
//! long or how old a film may be (docs/conception/01-produit.md, "Mes goûts").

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
                    .table(ProfilePreferences::Table)
                    .if_not_exists()
                    .col(string_len(ProfilePreferences::ProfileId, ID_LEN).primary_key())
                    .col(text(ProfilePreferences::About))
                    // Lists of keys, as JSON text.
                    .col(text(ProfilePreferences::LikedGenres))
                    .col(text(ProfilePreferences::AvoidedGenres))
                    .col(text(ProfilePreferences::Watches))
                    .col(string_len(ProfilePreferences::Audience, 16))
                    .col(integer_null(ProfilePreferences::MaxFilmMinutes))
                    .col(integer_null(ProfilePreferences::FilmsFromYear))
                    .col(date_time(ProfilePreferences::UpdatedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_profile_preferences_profile")
                            .from(ProfilePreferences::Table, ProfilePreferences::ProfileId)
                            .to(Profiles::Table, Profiles::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(ProfilePreferences::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum ProfilePreferences {
    Table,
    ProfileId,
    About,
    LikedGenres,
    AvoidedGenres,
    Watches,
    Audience,
    MaxFilmMinutes,
    FilmsFromYear,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum Profiles {
    Table,
    Id,
}
