//! An invitation to a conversation waits for the answer of the person invited: the
//! agent sees their records only once they accepted (docs/conception/07-securite.md).

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // One column per statement: SQLite alters one at a time.
        manager
            .alter_table(
                Table::alter()
                    .table(ConversationParticipants::Table)
                    // `pending`, `accepted` or `refused`. Those invited before had no
                    // choice: they count as having accepted.
                    .add_column(string_len(ConversationParticipants::Status, 10).default("accepted"))
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(ConversationParticipants::Table)
                    .add_column(date_time_null(ConversationParticipants::AnsweredAt))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for column in [
            ConversationParticipants::AnsweredAt,
            ConversationParticipants::Status,
        ] {
            manager
                .alter_table(
                    Table::alter()
                        .table(ConversationParticipants::Table)
                        .drop_column(column)
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }
}

#[derive(DeriveIden)]
enum ConversationParticipants {
    Table,
    Status,
    AnsweredAt,
}
