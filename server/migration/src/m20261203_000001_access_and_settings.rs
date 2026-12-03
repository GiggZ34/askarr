//! Access (server identity, pairing codes, devices) and settings (plain and encrypted).
//!
//! Dates are `date_time` columns holding UTC (MySQL `TIMESTAMP` ends in 2038).

use sea_orm_migration::{prelude::*, schema::*};

/// UUID v7 rendered as text.
const ID_LEN: u32 = 36;
/// Hex-encoded SHA-256.
const HASH_LEN: u32 = 64;
/// Settings and secret keys, e.g. `provider.claude.api_key`.
const KEY_LEN: u32 = 64;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(ServerIdentity::Table)
                    .if_not_exists()
                    .col(integer(ServerIdentity::Id).primary_key())
                    .col(string_len(ServerIdentity::ServerId, ID_LEN))
                    .col(date_time(ServerIdentity::CreatedAt))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(PairingCodes::Table)
                    .if_not_exists()
                    .col(string_len(PairingCodes::Id, ID_LEN).primary_key())
                    .col(string_len_uniq(PairingCodes::CodeHash, HASH_LEN))
                    .col(string_len(PairingCodes::CreatedBy, ID_LEN))
                    .col(integer(PairingCodes::FailedAttempts).default(0))
                    .col(date_time(PairingCodes::ExpiresAt))
                    .col(date_time_null(PairingCodes::UsedAt))
                    .col(date_time(PairingCodes::CreatedAt))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Devices::Table)
                    .if_not_exists()
                    .col(string_len(Devices::Id, ID_LEN).primary_key())
                    .col(string_len_uniq(Devices::TokenHash, HASH_LEN))
                    .col(string_len(Devices::Name, 100))
                    .col(string_len(Devices::Platform, 16))
                    .col(string_len(Devices::AppVersion, 32))
                    .col(date_time(Devices::CreatedAt))
                    .col(date_time(Devices::LastSeenAt))
                    .col(date_time_null(Devices::RevokedAt))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Settings::Table)
                    .if_not_exists()
                    .col(string_len(Settings::Key, KEY_LEN).primary_key())
                    .col(text(Settings::Value))
                    .col(date_time(Settings::UpdatedAt))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(Secrets::Table)
                    .if_not_exists()
                    .col(string_len(Secrets::Key, KEY_LEN).primary_key())
                    .col(var_binary(Secrets::Nonce, 32))
                    .col(blob(Secrets::Ciphertext))
                    .col(date_time(Secrets::UpdatedAt))
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for table in [
            Secrets::Table.into_iden(),
            Settings::Table.into_iden(),
            Devices::Table.into_iden(),
            PairingCodes::Table.into_iden(),
            ServerIdentity::Table.into_iden(),
        ] {
            manager
                .drop_table(Table::drop().table(table).if_exists().to_owned())
                .await?;
        }
        Ok(())
    }
}

#[derive(DeriveIden)]
enum ServerIdentity {
    Table,
    Id,
    ServerId,
    CreatedAt,
}

#[derive(DeriveIden)]
enum PairingCodes {
    Table,
    Id,
    CodeHash,
    CreatedBy,
    FailedAttempts,
    ExpiresAt,
    UsedAt,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Devices {
    Table,
    Id,
    TokenHash,
    Name,
    Platform,
    AppVersion,
    CreatedAt,
    LastSeenAt,
    RevokedAt,
}

#[derive(DeriveIden)]
enum Settings {
    Table,
    Key,
    Value,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum Secrets {
    Table,
    Key,
    Nonce,
    Ciphertext,
    UpdatedAt,
}
