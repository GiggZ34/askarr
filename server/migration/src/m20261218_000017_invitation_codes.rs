//! A person of the household joins without Jellyfin: the owner creates their profile and
//! gives them a code that leads to it. A profile can then be linked to a Jellyfin account,
//! whose name is kept apart from the one the person goes by.

use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Empty: a code for one of the owner's devices, as before.
        manager
            .alter_table(
                Table::alter()
                    .table(PairingCodes::Table)
                    .add_column(string_len_null(PairingCodes::ProfileId, 64))
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(Profiles::Table)
                    .add_column(string_len_null(Profiles::JellyfinUserName, 100))
                    .to_owned(),
            )
            .await?;
        // Until now a linked profile was named after its Jellyfin account.
        manager
            .exec_stmt(
                Query::update()
                    .table(Profiles::Table)
                    .value(Profiles::JellyfinUserName, Expr::col(Profiles::Name))
                    .and_where(Expr::col(Profiles::JellyfinUserId).is_not_null())
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Profiles::Table)
                    .drop_column(Profiles::JellyfinUserName)
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(PairingCodes::Table)
                    .drop_column(PairingCodes::ProfileId)
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum PairingCodes {
    Table,
    ProfileId,
}

#[derive(DeriveIden)]
enum Profiles {
    Table,
    Name,
    JellyfinUserId,
    JellyfinUserName,
}
