//! Conversations with the agent, what its tools did, the titles they returned and the
//! proposals (docs/conception/04-donnees.md, "Discussions" and "Propositions et ajouts").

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
                    .table(Conversations::Table)
                    .if_not_exists()
                    .col(string_len(Conversations::Id, ID_LEN).primary_key())
                    // Start of the first message; empty until then.
                    .col(text(Conversations::Title))
                    .col(string_len(Conversations::Provider, 16))
                    .col(string_len(Conversations::Model, 64))
                    .col(string_len_null(Conversations::BackendSessionId, 64))
                    .col(date_time(Conversations::CreatedAt))
                    .col(date_time(Conversations::UpdatedAt))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_conversations_updated_at")
                    .table(Conversations::Table)
                    .col(Conversations::UpdatedAt)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Messages::Table)
                    .if_not_exists()
                    .col(string_len(Messages::Id, ID_LEN).primary_key())
                    .col(string_len(Messages::ConversationId, ID_LEN))
                    .col(string_len(Messages::Role, 16))
                    .col(text(Messages::Text))
                    .col(string_len(Messages::Status, 16))
                    .col(string_len_null(Messages::ErrorCode, 64))
                    .col(integer_null(Messages::InputTokens))
                    .col(integer_null(Messages::OutputTokens))
                    .col(integer_null(Messages::DurationMs))
                    .col(date_time(Messages::CreatedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_messages_conversation")
                            .from(Messages::Table, Messages::ConversationId)
                            .to(Conversations::Table, Conversations::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_messages_conversation")
                    .table(Messages::Table)
                    .col(Messages::ConversationId)
                    .to_owned(),
            )
            .await?;
        // The messages of the day are counted against the daily limit.
        manager
            .create_index(
                Index::create()
                    .name("idx_messages_created_at")
                    .table(Messages::Table)
                    .col(Messages::CreatedAt)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(ToolCalls::Table)
                    .if_not_exists()
                    .col(string_len(ToolCalls::Id, ID_LEN).primary_key())
                    .col(string_len(ToolCalls::MessageId, ID_LEN))
                    .col(string_len(ToolCalls::Name, 64))
                    // JSON of what the model sent.
                    .col(text(ToolCalls::Input))
                    .col(boolean(ToolCalls::Ok))
                    .col(string_len_null(ToolCalls::Summary, 255))
                    .col(integer_null(ToolCalls::DurationMs))
                    .col(date_time(ToolCalls::CreatedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_tool_calls_message")
                            .from(ToolCalls::Table, ToolCalls::MessageId)
                            .to(Messages::Table, Messages::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_tool_calls_message")
                    .table(ToolCalls::Table)
                    .col(ToolCalls::MessageId)
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(SeenTitles::Table)
                    .if_not_exists()
                    .col(string_len(SeenTitles::ConversationId, ID_LEN))
                    .col(string_len(SeenTitles::MediaType, 8))
                    .col(integer(SeenTitles::TmdbId))
                    .col(date_time(SeenTitles::FirstSeenAt))
                    .primary_key(
                        Index::create()
                            .col(SeenTitles::ConversationId)
                            .col(SeenTitles::MediaType)
                            .col(SeenTitles::TmdbId),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_seen_titles_conversation")
                            .from(SeenTitles::Table, SeenTitles::ConversationId)
                            .to(Conversations::Table, Conversations::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Proposals::Table)
                    .if_not_exists()
                    .col(string_len(Proposals::Id, ID_LEN).primary_key())
                    // Both are emptied, not the proposal, when the conversation is deleted.
                    .col(string_len_null(Proposals::ConversationId, ID_LEN))
                    .col(string_len_null(Proposals::MessageId, ID_LEN))
                    .col(string_len(Proposals::TitleId, ID_LEN))
                    .col(integer(Proposals::Rank))
                    .col(text(Proposals::Reason))
                    .col(string_len(Proposals::LibraryStatus, 16))
                    .col(string_len(Proposals::Status, 16))
                    .col(date_time(Proposals::ExpiresAt))
                    .col(date_time(Proposals::CreatedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_proposals_conversation")
                            .from(Proposals::Table, Proposals::ConversationId)
                            .to(Conversations::Table, Conversations::Id)
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_proposals_message")
                            .from(Proposals::Table, Proposals::MessageId)
                            .to(Messages::Table, Messages::Id)
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_proposals_title")
                            .from(Proposals::Table, Proposals::TitleId)
                            .to(Titles::Table, Titles::Id),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_proposals_message")
                    .table(Proposals::Table)
                    .col(Proposals::MessageId)
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_proposals_conversation")
                    .table(Proposals::Table)
                    .col(Proposals::ConversationId)
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in [
            Proposals::Table.into_iden(),
            SeenTitles::Table.into_iden(),
            ToolCalls::Table.into_iden(),
            Messages::Table.into_iden(),
            Conversations::Table.into_iden(),
        ] {
            manager
                .drop_table(Table::drop().table(table).if_exists().to_owned())
                .await?;
        }
        Ok(())
    }
}

#[derive(DeriveIden)]
enum Conversations {
    Table,
    Id,
    Title,
    Provider,
    Model,
    BackendSessionId,
    CreatedAt,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum Messages {
    Table,
    Id,
    ConversationId,
    Role,
    Text,
    Status,
    ErrorCode,
    InputTokens,
    OutputTokens,
    DurationMs,
    CreatedAt,
}

#[derive(DeriveIden)]
enum ToolCalls {
    Table,
    Id,
    MessageId,
    Name,
    Input,
    Ok,
    Summary,
    DurationMs,
    CreatedAt,
}

#[derive(DeriveIden)]
enum SeenTitles {
    Table,
    ConversationId,
    MediaType,
    TmdbId,
    FirstSeenAt,
}

#[derive(DeriveIden)]
enum Proposals {
    Table,
    Id,
    ConversationId,
    MessageId,
    TitleId,
    Rank,
    Reason,
    LibraryStatus,
    Status,
    ExpiresAt,
    CreatedAt,
}

/// Created by an earlier migration.
#[derive(DeriveIden)]
enum Titles {
    Table,
    Id,
}
