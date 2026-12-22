//! A proposal can name one episode of a series: the one a person described, found by
//! the agent in the episodes of a season.

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Empty: a proposal of a whole title, as before. One column at a time: SQLite
        // takes no more.
        for column in [
            integer_null(Proposals::Season),
            integer_null(Proposals::Episode),
            string_len_null(Proposals::EpisodeName, 300),
        ] {
            manager
                .alter_table(
                    Table::alter()
                        .table(Proposals::Table)
                        .add_column(column)
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for column in [Proposals::EpisodeName, Proposals::Episode, Proposals::Season] {
            manager
                .alter_table(
                    Table::alter()
                        .table(Proposals::Table)
                        .drop_column(column)
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }
}

#[derive(DeriveIden)]
enum Proposals {
    Table,
    Season,
    Episode,
    EpisodeName,
}
