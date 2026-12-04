//! Vectors of the reviews, for the optional search in reviews
//! (docs/conception/04-donnees.md, "Recherche dans les avis").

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
                    .table(ReviewEmbeddings::Table)
                    .if_not_exists()
                    .col(string_len(ReviewEmbeddings::FicheId, ID_LEN).primary_key())
                    // `voyage` or `mistral`.
                    .col(string_len(ReviewEmbeddings::Provider, 16))
                    .col(string_len(ReviewEmbeddings::Model, 64))
                    .col(integer(ReviewEmbeddings::Dimensions))
                    // 32-bit floats, little-endian.
                    .col(blob(ReviewEmbeddings::Vector))
                    // SHA-256 of the indexed text, in hexadecimal.
                    .col(string_len(ReviewEmbeddings::ContentHash, 64))
                    .col(date_time(ReviewEmbeddings::CreatedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_review_embeddings_fiche")
                            .from(ReviewEmbeddings::Table, ReviewEmbeddings::FicheId)
                            .to(Fiches::Table, Fiches::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(ReviewEmbeddings::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum ReviewEmbeddings {
    Table,
    FicheId,
    Provider,
    Model,
    Dimensions,
    Vector,
    ContentHash,
    CreatedAt,
}

/// Created by an earlier migration.
#[derive(DeriveIden)]
enum Fiches {
    Table,
    Id,
}
