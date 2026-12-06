//! Conversations for several people of the household: the person who opens one invites
//! others by mentioning them, and the agent then looks for what suits them all
//! (docs/conception/03-agent.md, "Discussion à plusieurs").
//!
//! A conversation keeps the profile that opened it and gains the profiles invited to
//! it. A message of a person says who wrote it.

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
                    .table(ConversationParticipants::Table)
                    .if_not_exists()
                    .col(string_len(ConversationParticipants::ConversationId, ID_LEN))
                    .col(string_len(ConversationParticipants::ProfileId, ID_LEN))
                    .col(date_time(ConversationParticipants::CreatedAt))
                    .primary_key(
                        Index::create()
                            .col(ConversationParticipants::ConversationId)
                            .col(ConversationParticipants::ProfileId),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_conversation_participants_conversation")
                            .from(
                                ConversationParticipants::Table,
                                ConversationParticipants::ConversationId,
                            )
                            .to(Conversations::Table, Conversations::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_conversation_participants_profile")
                            .from(
                                ConversationParticipants::Table,
                                ConversationParticipants::ProfileId,
                            )
                            .to(Profiles::Table, Profiles::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        // The history of a person lists the conversations they were invited to.
        manager
            .create_index(
                Index::create()
                    .name("idx_conversation_participants_profile")
                    .table(ConversationParticipants::Table)
                    .col(ConversationParticipants::ProfileId)
                    .to_owned(),
            )
            .await?;
        // Empty for the messages written before: they are the opener's.
        manager
            .alter_table(
                Table::alter()
                    .table(Messages::Table)
                    .add_column(string_len_null(Messages::AuthorProfileId, ID_LEN))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Messages::Table)
                    .drop_column(Messages::AuthorProfileId)
                    .to_owned(),
            )
            .await?;
        manager
            .drop_table(Table::drop().table(ConversationParticipants::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum ConversationParticipants {
    Table,
    ConversationId,
    ProfileId,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Conversations {
    Table,
    Id,
}

#[derive(DeriveIden)]
enum Profiles {
    Table,
    Id,
}

#[derive(DeriveIden)]
enum Messages {
    Table,
    AuthorProfileId,
}
