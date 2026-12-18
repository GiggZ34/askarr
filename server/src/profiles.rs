//! Profiles: the people of one installation.
//!
//! The account is the owner's: connections, models and devices. A profile is one person,
//! with their own records, conversations and additions; the library is shared
//! (docs/conception/01-produit.md, "Compte et profils"). The owner pairs with a code;
//! the others sign in with their Jellyfin account, which creates their profile.

use chrono::{DateTime, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DbErr, EntityTrait, QueryFilter, QueryOrder, Set, TransactionTrait,
    sea_query::Expr,
};
use serde::Serialize;
use thiserror::Error;
use utoipa::ToSchema;

pub use migration::OWNER_PROFILE_ID;

use crate::store::{
    self, Db,
    entities::{
        conversation, conversation_participant, device, fiche, letterboxd_follow, message, pairing_code,
        profile, profile_preference, profile_streaming, proposal, watchlist_entry,
    },
};
use crate::text::unaccented;

const ROLE_OWNER: &str = "owner";
const ROLE_MEMBER: &str = "member";
pub const MAX_NAME_CHARS: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Holds the account: connections, models, devices and profiles.
    Owner,
    /// Uses the installation with their own records and conversations.
    Member,
}

/// A profile, as the app shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    /// The name the person goes by: the one they chose, else their Jellyfin account's.
    /// Empty: an owner who has given none.
    pub name: String,
    pub role: Role,
    /// Removed by the owner: it cannot sign in until restored.
    pub removed: bool,
    /// Declared by the owner as another profile of theirs: it may run on their
    /// subscriptions. Always false for the owner's profile.
    pub owners_own: bool,
    /// The name of the Jellyfin account linked to this profile. Empty for the owner,
    /// whose account is the one of the Jellyfin connection.
    pub jellyfin: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Profile {
    pub fn is_owner(&self) -> bool {
        self.role == Role::Owner
    }

    /// Whether this person holds the subscriptions of the installation: the owner,
    /// under this profile or another one they declared as theirs.
    pub fn holds_subscriptions(&self) -> bool {
        self.is_owner() || self.owners_own
    }
}

impl From<profile::Model> for Profile {
    fn from(row: profile::Model) -> Self {
        Self {
            role: if row.role == ROLE_OWNER {
                Role::Owner
            } else {
                Role::Member
            },
            removed: row.removed_at.is_some(),
            // The owner's profile needs no declaration.
            owners_own: row.owners_own && row.role != ROLE_OWNER,
            created_at: row.created_at.and_utc(),
            jellyfin: row.jellyfin_user_name.filter(|_| row.jellyfin_user_id.is_some()),
            id: row.id,
            name: row.name,
        }
    }
}

/// Someone of the household, as the others name them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Person {
    pub id: String,
    /// The name of the Jellyfin account. Empty: an owner who linked none.
    pub name: String,
}

/// A member whose watch history can be imported.
#[derive(Debug, Clone)]
pub struct LinkedMember {
    pub profile_id: String,
    /// The name of the Jellyfin account.
    pub name: String,
    pub jellyfin_user_id: String,
    pub synced_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("profile not found")]
    NotFound,
    #[error("this profile was removed by the owner")]
    Removed,
    #[error("the owner's profile cannot be changed this way")]
    Owner,
    #[error("another profile already has this name")]
    NameTaken,
    #[error("this Jellyfin account is already linked to another profile")]
    JellyfinTaken,
    #[error("this profile is already linked to a Jellyfin account")]
    AlreadyLinked,
    #[error(transparent)]
    Db(#[from] DbErr),
}

#[derive(Clone)]
pub struct Profiles {
    db: Db,
}

impl Profiles {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// A profile that can use the installation: known and not removed.
    pub async fn active(&self, id: &str) -> Result<Option<Profile>, DbErr> {
        Ok(profile::Entity::find_by_id(id)
            .filter(profile::Column::RemovedAt.is_null())
            .one(&self.db)
            .await?
            .map(Profile::from))
    }

    /// Every profile, the owner first, then by name. Removed ones are included.
    pub async fn list(&self) -> Result<Vec<Profile>, DbErr> {
        let mut profiles: Vec<Profile> = profile::Entity::find()
            .order_by_asc(profile::Column::Name)
            .order_by_asc(profile::Column::Id)
            .all(&self.db)
            .await?
            .into_iter()
            .map(Profile::from)
            .collect();
        profiles.sort_by_key(|profile| !profile.is_owner());
        Ok(profiles)
    }

    /// The people of the household other than this one: those a conversation can be
    /// shared with. The owner first, then by name. Removed profiles are left out.
    pub async fn others(&self, id: &str) -> Result<Vec<Person>, DbErr> {
        let mut rows = profile::Entity::find()
            .filter(profile::Column::RemovedAt.is_null())
            .filter(profile::Column::Id.ne(id))
            .order_by_asc(profile::Column::Id)
            .all(&self.db)
            .await?;
        // Sorted here: the databases do not agree on the order of upper and lower case.
        rows.sort_by_key(|row| (row.role != ROLE_OWNER, row.name.to_lowercase()));
        Ok(rows
            .into_iter()
            .map(|row| Person {
                id: row.id,
                name: row.name,
            })
            .collect())
    }

    /// The names of these profiles, by id.
    pub async fn names(&self) -> Result<std::collections::HashMap<String, String>, DbErr> {
        Ok(profile::Entity::find()
            .all(&self.db)
            .await?
            .into_iter()
            .map(|row| (row.id, row.name))
            .collect())
    }

    /// The profile of a Jellyfin account, created the first time it signs in under the
    /// account's name (made unique). A profile keeps the name it has: only the account's
    /// name follows Jellyfin.
    pub async fn member_for(&self, jellyfin_user_id: &str, name: &str) -> Result<Profile, ProfileError> {
        let account: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
        let existing = profile::Entity::find()
            .filter(profile::Column::JellyfinUserId.eq(jellyfin_user_id))
            .one(&self.db)
            .await?;
        let row = match existing {
            Some(row) if row.removed_at.is_some() => return Err(ProfileError::Removed),
            Some(row) if row.jellyfin_user_name.as_deref() == Some(account.as_str()) => row,
            Some(row) => {
                let mut renamed: profile::ActiveModel = row.into();
                renamed.jellyfin_user_name = Set(Some(account));
                renamed.update(&self.db).await?
            }
            None => {
                let name = self.free_name(&account).await?;
                self.insert_member(name, Some((jellyfin_user_id, account)))
                    .await?
            }
        };
        Ok(row.into())
    }

    /// A profile the owner creates for someone who joins with a code. The name must be
    /// free.
    pub async fn invite(&self, name: &str) -> Result<Profile, ProfileError> {
        let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
        if self.name_taken(&name, None).await? {
            return Err(ProfileError::NameTaken);
        }
        Ok(self.insert_member(name, None).await?.into())
    }

    /// Links a member's profile to their Jellyfin account. What the profile holds stays;
    /// what the account watched is added by the next import.
    pub async fn link_jellyfin(
        &self,
        id: &str,
        jellyfin_user_id: &str,
        account: &str,
    ) -> Result<Profile, ProfileError> {
        let taken = profile::Entity::find()
            .filter(profile::Column::JellyfinUserId.eq(jellyfin_user_id))
            .filter(profile::Column::Id.ne(id))
            .one(&self.db)
            .await?;
        if taken.is_some() {
            return Err(ProfileError::JellyfinTaken);
        }
        let Some(row) = self.row(id).await? else {
            return Err(ProfileError::NotFound);
        };
        if row.role == ROLE_OWNER {
            return Err(ProfileError::Owner);
        }
        match row.jellyfin_user_id.as_deref() {
            Some(linked) if linked != jellyfin_user_id => return Err(ProfileError::AlreadyLinked),
            _ => {}
        }
        let mut row: profile::ActiveModel = row.into();
        // What the account watched is imported from the start.
        row.jellyfin_synced_at = Set(None);
        row.jellyfin_user_id = Set(Some(jellyfin_user_id.to_owned()));
        row.jellyfin_user_name = Set(Some(account.trim().chars().take(MAX_NAME_CHARS).collect()));
        Ok(row.update(&self.db).await?.into())
    }

    async fn row(&self, id: &str) -> Result<Option<profile::Model>, DbErr> {
        profile::Entity::find_by_id(id)
            .filter(profile::Column::RemovedAt.is_null())
            .one(&self.db)
            .await
    }

    async fn insert_member(
        &self,
        name: String,
        jellyfin: Option<(&str, String)>,
    ) -> Result<profile::Model, DbErr> {
        let (jellyfin_user_id, jellyfin_user_name) = match jellyfin {
            Some((id, account)) => (Some(id.to_owned()), Some(account)),
            None => (None, None),
        };
        profile::ActiveModel {
            id: Set(store::new_id()),
            name: Set(name),
            role: Set(ROLE_MEMBER.to_owned()),
            jellyfin_user_id: Set(jellyfin_user_id),
            jellyfin_user_name: Set(jellyfin_user_name),
            jellyfin_synced_at: Set(None),
            removed_at: Set(None),
            created_at: Set(store::now()),
            owners_own: Set(false),
        }
        .insert(&self.db)
        .await
    }

    /// Whether a profile that is not removed, other than `except`, has this name,
    /// whatever its case and accents: a mention reads names that way.
    async fn name_taken(&self, name: &str, except: Option<&str>) -> Result<bool, DbErr> {
        let wanted = unaccented(name.trim());
        Ok(profile::Entity::find()
            .filter(profile::Column::RemovedAt.is_null())
            .all(&self.db)
            .await?
            .iter()
            .any(|row| Some(row.id.as_str()) != except && unaccented(row.name.trim()) == wanted))
    }

    /// `wanted`, or `wanted 2`, `wanted 3`… the first that no profile has, within the
    /// length of a name.
    async fn free_name(&self, wanted: &str) -> Result<String, DbErr> {
        if !self.name_taken(wanted, None).await? {
            return Ok(wanted.to_owned());
        }
        let mut n = 2;
        loop {
            let suffix = format!(" {n}");
            let stem: String = wanted
                .chars()
                .take(MAX_NAME_CHARS - suffix.chars().count())
                .collect();
            let candidate = format!("{}{suffix}", stem.trim_end());
            if !self.name_taken(&candidate, None).await? {
                return Ok(candidate);
            }
            n += 1;
        }
    }

    /// Gives a profile the name the person chose. Two profiles that are not removed
    /// never share a name, whatever its case: a mention names one person.
    pub async fn rename(&self, id: &str, name: &str) -> Result<Profile, ProfileError> {
        let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
        if self.name_taken(&name, Some(id)).await? {
            return Err(ProfileError::NameTaken);
        }
        let Some(row) = self.row(id).await? else {
            return Err(ProfileError::NotFound);
        };
        let mut row: profile::ActiveModel = row.into();
        row.name = Set(name);
        Ok(row.update(&self.db).await?.into())
    }

    /// Names the owner's profile after the Jellyfin account they link, unless they
    /// already chose a name. A name a member already has gets a number.
    pub async fn name_owner_if_unnamed(&self, name: &str) -> Result<(), DbErr> {
        let owner = profile::Entity::find_by_id(OWNER_PROFILE_ID)
            .one(&self.db)
            .await?;
        if owner.is_none_or(|owner| !owner.name.is_empty()) {
            return Ok(());
        }
        let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
        let name = self.free_name(&name).await?;
        profile::Entity::update_many()
            .col_expr(profile::Column::Name, Expr::value(name))
            .filter(profile::Column::Id.eq(OWNER_PROFILE_ID))
            .filter(profile::Column::Name.eq(""))
            .exec(&self.db)
            .await?;
        Ok(())
    }

    /// Removes a member: its devices stop working at once and its Jellyfin account
    /// cannot sign in. Its records and conversations are kept, for a restore.
    pub async fn remove(&self, id: &str) -> Result<(), ProfileError> {
        if id == OWNER_PROFILE_ID {
            return Err(ProfileError::Owner);
        }
        let now = store::now();
        let txn = self.db.begin().await?;
        let removed = profile::Entity::update_many()
            .col_expr(profile::Column::RemovedAt, Expr::value(now))
            .filter(profile::Column::Id.eq(id))
            .filter(profile::Column::RemovedAt.is_null())
            .exec(&txn)
            .await?;
        if removed.rows_affected == 0 {
            txn.rollback().await?;
            return Err(ProfileError::NotFound);
        }
        device::Entity::update_many()
            .col_expr(device::Column::RevokedAt, Expr::value(now))
            .filter(device::Column::ProfileId.eq(id))
            .filter(device::Column::RevokedAt.is_null())
            .exec(&txn)
            .await?;
        txn.commit().await?;
        Ok(())
    }

    /// Declares a member as another profile of the owner, or takes that back.
    pub async fn set_owners_own(&self, id: &str, owners_own: bool) -> Result<(), ProfileError> {
        if id == OWNER_PROFILE_ID {
            return Err(ProfileError::Owner);
        }
        let row = profile::Entity::find_by_id(id)
            .one(&self.db)
            .await?
            .ok_or(ProfileError::NotFound)?;
        let mut row: profile::ActiveModel = row.into();
        row.owners_own = Set(owners_own);
        row.update(&self.db).await?;
        Ok(())
    }

    /// Erases a member at their own request: the profile and all that is theirs, the
    /// conversations they opened with what was said in them, what they wrote in the
    /// conversations of others, their proposals, records, list to watch, subscriptions,
    /// preferences and devices. The journal of additions is the installation's: its
    /// entries stay, without a name. Their Jellyfin account is the owner's, untouched.
    pub async fn erase(&self, id: &str) -> Result<(), ProfileError> {
        if id == OWNER_PROFILE_ID {
            return Err(ProfileError::Owner);
        }
        let txn = self.db.begin().await?;
        // Messages, tool calls, seen titles and invitations go with their conversation.
        conversation::Entity::delete_many()
            .filter(conversation::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        message::Entity::delete_many()
            .filter(message::Column::AuthorProfileId.eq(id))
            .exec(&txn)
            .await?;
        conversation_participant::Entity::delete_many()
            .filter(conversation_participant::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        proposal::Entity::delete_many()
            .filter(proposal::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        // Their review embeddings go with the records.
        fiche::Entity::delete_many()
            .filter(fiche::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        watchlist_entry::Entity::delete_many()
            .filter(watchlist_entry::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        profile_streaming::Entity::delete_many()
            .filter(profile_streaming::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        profile_preference::Entity::delete_many()
            .filter(profile_preference::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        device::Entity::delete_many()
            .filter(device::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        pairing_code::Entity::delete_many()
            .filter(pairing_code::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        letterboxd_follow::Entity::delete_many()
            .filter(letterboxd_follow::Column::ProfileId.eq(id))
            .exec(&txn)
            .await?;
        let erased = profile::Entity::delete_by_id(id).exec(&txn).await?;
        if erased.rows_affected == 0 {
            txn.rollback().await?;
            return Err(ProfileError::NotFound);
        }
        txn.commit().await?;
        Ok(())
    }

    /// Lets a removed member sign in again. Its devices stay revoked. Refused when
    /// someone took its name meanwhile: renaming that person comes first.
    pub async fn restore(&self, id: &str) -> Result<(), ProfileError> {
        let Some(row) = profile::Entity::find_by_id(id).one(&self.db).await? else {
            return Err(ProfileError::NotFound);
        };
        if row.removed_at.is_some() && self.name_taken(&row.name, Some(id)).await? {
            return Err(ProfileError::NameTaken);
        }
        let restored = profile::Entity::update_many()
            .col_expr(
                profile::Column::RemovedAt,
                Expr::value(Option::<chrono::NaiveDateTime>::None),
            )
            .filter(profile::Column::Id.eq(id))
            .filter(profile::Column::RemovedAt.is_not_null())
            .exec(&self.db)
            .await?;
        if restored.rows_affected == 0 {
            return Err(ProfileError::NotFound);
        }
        Ok(())
    }

    /// The members whose watch history Jellyfin can give.
    pub async fn linked_members(&self) -> Result<Vec<LinkedMember>, DbErr> {
        Ok(profile::Entity::find()
            .filter(profile::Column::RemovedAt.is_null())
            .filter(profile::Column::JellyfinUserId.is_not_null())
            .all(&self.db)
            .await?
            .into_iter()
            .filter_map(|row| {
                Some(LinkedMember {
                    jellyfin_user_id: row.jellyfin_user_id?,
                    synced_at: row.jellyfin_synced_at.map(|at| at.and_utc()),
                    profile_id: row.id,
                    name: row.jellyfin_user_name.unwrap_or(row.name),
                })
            })
            .collect())
    }

    pub async fn linked_member(&self, id: &str) -> Result<Option<LinkedMember>, DbErr> {
        Ok(self
            .linked_members()
            .await?
            .into_iter()
            .find(|member| member.profile_id == id))
    }

    pub async fn mark_synced(&self, id: &str, at: DateTime<Utc>) -> Result<(), DbErr> {
        profile::Entity::update_many()
            .col_expr(profile::Column::JellyfinSyncedAt, Expr::value(at.naive_utc()))
            .filter(profile::Column::Id.eq(id))
            .exec(&self.db)
            .await?;
        Ok(())
    }
}

/// Where the Jellyfin token of a member is kept among the secrets.
pub fn jellyfin_token_secret(profile_id: &str) -> String {
    format!("jellyfin.access_token.{profile_id}")
}
