//! Review interviews: conversations in which the agent helps a person say what they
//! thought of a title (docs/conception/03-agent.md, "Entretien d'avis").
//!
//! A conversation has a kind, and a review interview knows the title it is about. An
//! answer of the agent that is the review itself is marked as such.

use sea_orm_migration::{prelude::*, schema::*};

/// UUID v7 rendered as text.
const ID_LEN: u32 = 36;
const KIND_LEN: u32 = 16;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // One column per statement: SQLite takes no more.
        manager
            .alter_table(
                Table::alter()
                    .table(Conversations::Table)
                    .add_column(string_len(Conversations::Kind, KIND_LEN).default("discussion"))
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(Conversations::Table)
                    .add_column(string_len_null(Conversations::TitleId, ID_LEN))
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(Messages::Table)
                    .add_column(boolean(Messages::ReviewDraft).default(false))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // The interviews do not fit the old schema, where every conversation is listed.
        manager
            .get_connection()
            .execute_unprepared("DELETE FROM conversations WHERE kind <> 'discussion'")
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(Messages::Table)
                    .drop_column(Messages::ReviewDraft)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(Conversations::Table)
                    .drop_column(Conversations::TitleId)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(Conversations::Table)
                    .drop_column(Conversations::Kind)
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum Conversations {
    Table,
    Kind,
    TitleId,
}

#[derive(DeriveIden)]
enum Messages {
    Table,
    ReviewDraft,
}
