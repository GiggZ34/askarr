//! Profiles: the people of one installation (docs/conception/04-donnees.md, "Accès").
//!
//! The account stays single: one owner, who holds the connections and the models. Each
//! person gets a profile, with their own records, conversations and additions. What
//! exists before this migration goes to the owner.

use sea_orm_migration::{prelude::*, schema::*};

/// UUID v7 rendered as text.
const ID_LEN: u32 = 36;

/// The profile of the owner always has this id: the server never has to look for it,
/// and a row written without a profile belongs to the owner.
pub const OWNER_PROFILE_ID: &str = "00000000-0000-7000-8000-000000000001";

/// The tables whose rows now belong to a profile.
const OWNED: [&str; 5] = ["devices", "fiches", "conversations", "proposals", "additions"];

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Profiles::Table)
                    .if_not_exists()
                    .col(string_len(Profiles::Id, ID_LEN).primary_key())
                    // Empty for the owner until they link a Jellyfin account.
                    .col(string_len(Profiles::Name, 100))
                    .col(string_len(Profiles::Role, 16))
                    .col(string_len_null(Profiles::JellyfinUserId, 64))
                    .col(date_time_null(Profiles::JellyfinSyncedAt))
                    .col(date_time_null(Profiles::RemovedAt))
                    .col(date_time(Profiles::CreatedAt))
                    .to_owned(),
            )
            .await?;
        // One profile per Jellyfin account. Profiles without one are not compared.
        manager
            .create_index(
                Index::create()
                    .name("idx_profiles_jellyfin_user")
                    .table(Profiles::Table)
                    .col(Profiles::JellyfinUserId)
                    .unique()
                    .to_owned(),
            )
            .await?;
        manager
            .exec_stmt(
                Query::insert()
                    .into_table(Profiles::Table)
                    .columns([Profiles::Id, Profiles::Name, Profiles::Role, Profiles::CreatedAt])
                    .values_panic([
                        OWNER_PROFILE_ID.into(),
                        "".into(),
                        "owner".into(),
                        Expr::current_timestamp(),
                    ])
                    .to_owned(),
            )
            .await?;

        for table in OWNED {
            manager
                .alter_table(
                    Table::alter()
                        .table(Alias::new(table))
                        .add_column(string_len(ProfileId, ID_LEN).default(OWNER_PROFILE_ID))
                        .to_owned(),
                )
                .await?;
        }

        // One record per title and per profile. The new index comes first: it starts
        // with the title, which MySQL needs for the foreign key the old one served.
        manager
            .create_index(
                Index::create()
                    .name("idx_fiches_title_profile")
                    .table(Alias::new("fiches"))
                    .col(Alias::new("title_id"))
                    .col(ProfileId)
                    .unique()
                    .to_owned(),
            )
            .await?;
        manager
            .drop_index(
                Index::drop()
                    .name("idx_fiches_title")
                    .table(Alias::new("fiches"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_conversations_profile")
                    .table(Alias::new("conversations"))
                    .col(ProfileId)
                    .col(Alias::new("updated_at"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_devices_profile")
                    .table(Alias::new("devices"))
                    .col(ProfileId)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Only the owner's rows fit the old schema: one record per title.
        let db = manager.get_connection();
        for table in OWNED {
            db.execute_unprepared(&format!(
                "DELETE FROM {table} WHERE profile_id <> '{OWNER_PROFILE_ID}'"
            ))
            .await?;
        }
        manager
            .create_index(
                Index::create()
                    .name("idx_fiches_title")
                    .table(Alias::new("fiches"))
                    .col(Alias::new("title_id"))
                    .unique()
                    .to_owned(),
            )
            .await?;
        for (name, table) in [
            ("idx_fiches_title_profile", "fiches"),
            ("idx_conversations_profile", "conversations"),
            ("idx_devices_profile", "devices"),
        ] {
            manager
                .drop_index(Index::drop().name(name).table(Alias::new(table)).to_owned())
                .await?;
        }
        for table in OWNED {
            manager
                .alter_table(
                    Table::alter()
                        .table(Alias::new(table))
                        .drop_column(ProfileId)
                        .to_owned(),
                )
                .await?;
        }
        manager
            .drop_table(Table::drop().table(Profiles::Table).if_exists().to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum Profiles {
    Table,
    Id,
    Name,
    Role,
    JellyfinUserId,
    JellyfinSyncedAt,
    RemovedAt,
    CreatedAt,
}

/// The column added to every table of [`OWNED`].
#[derive(DeriveIden)]
struct ProfileId;
