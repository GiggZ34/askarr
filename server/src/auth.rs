//! Pairing codes and devices.
//!
//! A phone is allowed because it was paired with a one-time code, which makes it a device
//! of the owner, or because its user signed in with a Jellyfin account, which makes it a
//! device of that person's profile (docs/conception/05-api.md section 2, 07-securite.md
//! section 3). Neither codes nor device tokens are stored: only their SHA-256.

use std::{
    collections::{HashMap, VecDeque},
    net::IpAddr,
    sync::Mutex,
    time::{Duration as StdDuration, Instant},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration, NaiveDateTime};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set,
    TransactionTrait,
    sea_query::{Expr, ExprTrait},
};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::{
    profiles::OWNER_PROFILE_ID,
    store::{
        self, Db,
        entities::{device, pairing_code, profile},
    },
};

/// 31 symbols without look-alikes (no 0/O, 1/I/L). 8 symbols ≈ 40 bits.
pub const CODE_ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
pub const CODE_LEN: usize = 8;
pub const CODE_TTL: Duration = Duration::minutes(10);
/// A code is cancelled after this many wrong attempts.
pub const MAX_FAILED_ATTEMPTS: i32 = 5;
/// Pairing attempts allowed per client address and per minute.
pub const ATTEMPTS_PER_MINUTE: usize = 5;
/// A device unused for this long is treated as revoked.
pub const DEVICE_INACTIVITY: Duration = Duration::days(180);
/// `last_seen_at` is written at most this often per device.
const LAST_SEEN_RESOLUTION: Duration = Duration::minutes(1);
/// Fixed code accepted by the development server only.
pub const DEV_PAIRING_CODE: &str = "ASKR-DEV2";

pub const MAX_DEVICE_NAME_LEN: usize = 100;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("the pairing code is invalid, expired or already used")]
    InvalidCode,
    #[error("too many pairing attempts from this address")]
    TooManyAttempts,
    #[error("invalid {field}: {reason}")]
    Invalid { field: &'static str, reason: String },
    #[error("device not found")]
    DeviceNotFound,
    #[error(transparent)]
    Db(#[from] sea_orm::DbErr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Ios,
    Android,
}

impl Platform {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "ios" => Some(Self::Ios),
            "android" => Some(Self::Android),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
        }
    }
}

/// A freshly created pairing code, in display form (`K7M2-9QXD`).
#[derive(Debug, Clone)]
pub struct NewPairingCode {
    pub code: String,
    pub expires_at: NaiveDateTime,
}

/// What a phone sends to pair.
#[derive(Debug, Clone)]
pub struct PairingRequest {
    pub code: String,
    pub device_name: String,
    pub platform: String,
    pub app_version: String,
}

/// What a phone says of itself when its user signs in.
#[derive(Debug, Clone)]
pub struct NewDevice {
    pub device_name: String,
    pub platform: String,
    pub app_version: String,
}

pub struct Auth {
    db: Db,
    dev: bool,
    attempts: Mutex<HashMap<IpAddr, VecDeque<Instant>>>,
}

impl Auth {
    pub fn new(db: Db, dev: bool) -> Self {
        Self {
            db,
            dev,
            attempts: Mutex::new(HashMap::new()),
        }
    }

    /// Creates a one-time code valid for 10 minutes, for a device of the owner.
    /// `created_by` is `startup`, `cli`, or the id of the device that asked for it.
    pub async fn create_code(&self, created_by: &str) -> Result<NewPairingCode, AuthError> {
        self.new_code(created_by, None).await
    }

    /// Creates a one-time code valid for 10 minutes that leads to a member's profile: the
    /// person joins with it, without Jellyfin. Their earlier codes stop working.
    pub async fn create_invitation(
        &self,
        created_by: &str,
        profile_id: &str,
    ) -> Result<NewPairingCode, AuthError> {
        pairing_code::Entity::delete_many()
            .filter(pairing_code::Column::ProfileId.eq(profile_id))
            .filter(pairing_code::Column::UsedAt.is_null())
            .exec(&self.db)
            .await?;
        self.new_code(created_by, Some(profile_id)).await
    }

    async fn new_code(
        &self,
        created_by: &str,
        profile_id: Option<&str>,
    ) -> Result<NewPairingCode, AuthError> {
        let code = generate_code();
        let now = store::now();
        let expires_at = now + CODE_TTL;
        pairing_code::ActiveModel {
            id: Set(store::new_id()),
            code_hash: Set(hash_code(&code)),
            created_by: Set(created_by.to_owned()),
            failed_attempts: Set(0),
            expires_at: Set(expires_at),
            used_at: Set(None),
            created_at: Set(now),
            profile_id: Set(profile_id.map(str::to_owned)),
        }
        .insert(&self.db)
        .await?;
        Ok(NewPairingCode {
            code: format_code(&code),
            expires_at,
        })
    }

    /// Exchanges a pairing code for a new device and its token: a device of the owner, or
    /// of the member an invitation code leads to. The token is returned here and never
    /// again.
    pub async fn pair(
        &self,
        request: PairingRequest,
        client: IpAddr,
    ) -> Result<(device::Model, String), AuthError> {
        let name = validate_device_name(&request.device_name)?;
        let platform = Platform::parse(&request.platform).ok_or_else(|| AuthError::Invalid {
            field: "platform",
            reason: "expected ios or android".into(),
        })?;
        let app_version = validate_app_version(&request.app_version)?;

        self.check_rate(client)?;

        let Some(code) = normalize_code(&request.code) else {
            self.record_failure().await?;
            return Err(AuthError::InvalidCode);
        };

        if self.dev && format_code(&code) == DEV_PAIRING_CODE {
            return self
                .insert_device(&name, platform, &app_version, OWNER_PROFILE_ID, None)
                .await;
        }

        let now = store::now();
        let found = pairing_code::Entity::find()
            .filter(pairing_code::Column::CodeHash.eq(hash_code(&code)))
            .filter(pairing_code::Column::UsedAt.is_null())
            .filter(pairing_code::Column::ExpiresAt.gt(now))
            .filter(pairing_code::Column::FailedAttempts.lt(MAX_FAILED_ATTEMPTS))
            .one(&self.db)
            .await?;
        let Some(found) = found else {
            self.record_failure().await?;
            return Err(AuthError::InvalidCode);
        };
        let profile_id = match found.profile_id.clone() {
            None => OWNER_PROFILE_ID.to_owned(),
            Some(profile_id) => {
                // A member removed since: their code leads nowhere.
                let active = profile::Entity::find_by_id(&profile_id)
                    .filter(profile::Column::RemovedAt.is_null())
                    .one(&self.db)
                    .await?;
                if active.is_none() {
                    self.record_failure().await?;
                    return Err(AuthError::InvalidCode);
                }
                profile_id
            }
        };
        self.insert_device(&name, platform, &app_version, &profile_id, Some(found.id))
            .await
    }

    /// Checks what a phone says of itself before its user's password is sent anywhere.
    pub fn check_device(&self, device: &NewDevice) -> Result<(), AuthError> {
        validate_device_name(&device.device_name)?;
        Platform::parse(&device.platform).ok_or_else(|| AuthError::Invalid {
            field: "platform",
            reason: "expected ios or android".into(),
        })?;
        validate_app_version(&device.app_version)?;
        Ok(())
    }

    /// A new device for a profile whose user just signed in. The token is returned here
    /// and never again.
    pub async fn add_device(
        &self,
        profile_id: &str,
        device: NewDevice,
    ) -> Result<(device::Model, String), AuthError> {
        let name = validate_device_name(&device.device_name)?;
        let platform = Platform::parse(&device.platform).ok_or_else(|| AuthError::Invalid {
            field: "platform",
            reason: "expected ios or android".into(),
        })?;
        let app_version = validate_app_version(&device.app_version)?;
        self.insert_device(&name, platform, &app_version, profile_id, None)
            .await
    }

    /// Inserts the device; when `code_id` is given, consumes that code in the same
    /// transaction. The conditional update makes a code usable once even under races.
    async fn insert_device(
        &self,
        name: &str,
        platform: Platform,
        app_version: &str,
        profile_id: &str,
        code_id: Option<String>,
    ) -> Result<(device::Model, String), AuthError> {
        let token = generate_token();
        let now = store::now();
        let txn = self.db.begin().await?;
        if let Some(code_id) = code_id {
            let consumed = pairing_code::Entity::update_many()
                .col_expr(pairing_code::Column::UsedAt, Expr::value(now))
                .filter(pairing_code::Column::Id.eq(code_id))
                .filter(pairing_code::Column::UsedAt.is_null())
                .exec(&txn)
                .await?;
            if consumed.rows_affected != 1 {
                txn.rollback().await?;
                return Err(AuthError::InvalidCode);
            }
        }
        let device = device::ActiveModel {
            id: Set(store::new_id()),
            token_hash: Set(hash_token(&token)),
            profile_id: Set(profile_id.to_owned()),
            name: Set(name.to_owned()),
            platform: Set(platform.as_str().to_owned()),
            app_version: Set(app_version.to_owned()),
            created_at: Set(now),
            last_seen_at: Set(now),
            revoked_at: Set(None),
        }
        .insert(&txn)
        .await?;
        txn.commit().await?;
        Ok((device, token))
    }

    /// A wrong code counts against every live code: after 5 wrong attempts they are
    /// cancelled, whichever code the attacker was aiming at.
    async fn record_failure(&self) -> Result<(), AuthError> {
        pairing_code::Entity::update_many()
            .col_expr(
                pairing_code::Column::FailedAttempts,
                Expr::col(pairing_code::Column::FailedAttempts).add(1),
            )
            .filter(pairing_code::Column::UsedAt.is_null())
            .filter(pairing_code::Column::ExpiresAt.gt(store::now()))
            .exec(&self.db)
            .await?;
        // Said once, when the limit is reached: the owner must know why a good code is
        // refused, and how to get another.
        let cancelled = pairing_code::Entity::find()
            .filter(pairing_code::Column::UsedAt.is_null())
            .filter(pairing_code::Column::ExpiresAt.gt(store::now()))
            .filter(pairing_code::Column::FailedAttempts.eq(MAX_FAILED_ATTEMPTS))
            .count(&self.db)
            .await?;
        if cancelled > 0 {
            tracing::warn!(
                cancelled,
                "pairing codes cancelled after {MAX_FAILED_ATTEMPTS} wrong attempts: create a new one with `askarr pair`"
            );
        }
        Ok(())
    }

    /// Counts one attempt to get in from this address: pairing and signing in share the
    /// same allowance.
    pub fn check_rate(&self, client: IpAddr) -> Result<(), AuthError> {
        let client = rate_key(client);
        let now = Instant::now();
        let window = StdDuration::from_secs(60);
        let mut attempts = self
            .attempts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Keep the map small: drop addresses with no recent attempt.
        attempts.retain(|_, times| times.back().is_some_and(|t| now.duration_since(*t) < window));
        let times = attempts.entry(client).or_default();
        while times.front().is_some_and(|t| now.duration_since(*t) >= window) {
            times.pop_front();
        }
        if times.len() >= ATTEMPTS_PER_MINUTE {
            return Err(AuthError::TooManyAttempts);
        }
        times.push_back(now);
        Ok(())
    }

    /// Returns the device owning `token`, if it is neither revoked nor stale.
    pub async fn authenticate(&self, token: &str) -> Result<Option<device::Model>, AuthError> {
        if token.is_empty() || token.len() > 128 {
            return Ok(None);
        }
        let now = store::now();
        let device = device::Entity::find()
            .filter(device::Column::TokenHash.eq(hash_token(token)))
            .filter(device::Column::RevokedAt.is_null())
            .filter(device::Column::LastSeenAt.gt(now - DEVICE_INACTIVITY))
            .one(&self.db)
            .await?;
        let Some(device) = device else {
            return Ok(None);
        };
        if now - device.last_seen_at >= LAST_SEEN_RESOLUTION {
            // Bookkeeping only: a failed write must not refuse a valid token.
            let updated = device::Entity::update_many()
                .col_expr(device::Column::LastSeenAt, Expr::value(now))
                .filter(device::Column::Id.eq(device.id.clone()))
                .exec(&self.db)
                .await;
            if let Err(e) = updated {
                tracing::warn!(error = %e, "could not record device activity");
            }
        }
        Ok(Some(device))
    }

    /// Devices that still work, most recently used first: those of one profile, or all.
    pub async fn list_devices(&self, profile_id: Option<&str>) -> Result<Vec<device::Model>, AuthError> {
        let mut query = device::Entity::find();
        if let Some(profile_id) = profile_id {
            query = query.filter(device::Column::ProfileId.eq(profile_id));
        }
        Ok(query
            .filter(device::Column::RevokedAt.is_null())
            .filter(device::Column::LastSeenAt.gt(store::now() - DEVICE_INACTIVITY))
            .order_by_desc(device::Column::LastSeenAt)
            .all(&self.db)
            .await?)
    }

    pub async fn has_active_devices(&self) -> Result<bool, AuthError> {
        let count = device::Entity::find()
            .filter(device::Column::RevokedAt.is_null())
            .filter(device::Column::LastSeenAt.gt(store::now() - DEVICE_INACTIVITY))
            .count(&self.db)
            .await?;
        Ok(count > 0)
    }

    /// Renames a device: any, or only one of the profile given.
    pub async fn rename_device(
        &self,
        id: &str,
        name: &str,
        profile_id: Option<&str>,
    ) -> Result<device::Model, AuthError> {
        let name = validate_device_name(name)?;
        let mut update = device::Entity::update_many()
            .col_expr(device::Column::Name, Expr::value(name))
            .filter(device::Column::Id.eq(id))
            .filter(device::Column::RevokedAt.is_null());
        if let Some(profile_id) = profile_id {
            update = update.filter(device::Column::ProfileId.eq(profile_id));
        }
        let result = update.exec(&self.db).await?;
        if result.rows_affected == 0 {
            return Err(AuthError::DeviceNotFound);
        }
        device::Entity::find_by_id(id)
            .one(&self.db)
            .await?
            .ok_or(AuthError::DeviceNotFound)
    }

    /// Revokes a device: its token stops working at once. Any device, or only one of
    /// the profile given.
    pub async fn revoke_device(&self, id: &str, profile_id: Option<&str>) -> Result<(), AuthError> {
        let mut update = device::Entity::update_many()
            .col_expr(device::Column::RevokedAt, Expr::value(store::now()))
            .filter(device::Column::Id.eq(id))
            .filter(device::Column::RevokedAt.is_null());
        if let Some(profile_id) = profile_id {
            update = update.filter(device::Column::ProfileId.eq(profile_id));
        }
        let result = update.exec(&self.db).await?;
        if result.rows_affected == 0 {
            return Err(AuthError::DeviceNotFound);
        }
        Ok(())
    }

    /// Revokes every device. Returns how many were revoked.
    pub async fn revoke_all(&self) -> Result<u64, AuthError> {
        let result = device::Entity::update_many()
            .col_expr(device::Column::RevokedAt, Expr::value(store::now()))
            .filter(device::Column::RevokedAt.is_null())
            .exec(&self.db)
            .await?;
        Ok(result.rows_affected)
    }
}

/// IPv6 hosts usually own a whole /64: limit them by prefix, not by address.
fn rate_key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) if v6.to_ipv4_mapped().is_none() => {
            let s = v6.segments();
            IpAddr::V6(std::net::Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
        }
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

fn generate_code() -> String {
    (0..CODE_LEN)
        .map(|_| CODE_ALPHABET[rand::random_range(0..CODE_ALPHABET.len())] as char)
        .collect()
}

fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    rand::fill(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// `K7M29QXD` → `K7M2-9QXD`.
pub fn format_code(code: &str) -> String {
    let (a, b) = code.split_at(code.len() / 2);
    format!("{a}-{b}")
}

/// Accepts what a person may type: lower case, spaces, dashes. Returns the 8 symbols,
/// or `None` if they cannot be a code.
pub fn normalize_code(raw: &str) -> Option<String> {
    let code: String = raw
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let valid = code.len() == CODE_LEN && code.bytes().all(|b| CODE_ALPHABET.contains(&b));
    valid.then_some(code)
}

fn hash_code(normalized: &str) -> String {
    sha256_hex(normalized.as_bytes())
}

pub fn hash_token(token: &str) -> String {
    sha256_hex(token.as_bytes())
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn validate_device_name(raw: &str) -> Result<String, AuthError> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > MAX_DEVICE_NAME_LEN {
        return Err(AuthError::Invalid {
            field: "deviceName",
            reason: format!("expected 1 to {MAX_DEVICE_NAME_LEN} characters"),
        });
    }
    if name.chars().any(char::is_control) {
        return Err(AuthError::Invalid {
            field: "deviceName",
            reason: "control characters are not allowed".into(),
        });
    }
    Ok(name.to_owned())
}

fn validate_app_version(raw: &str) -> Result<String, AuthError> {
    let version = raw.trim();
    semver::Version::parse(version).map_err(|_| AuthError::Invalid {
        field: "appVersion",
        reason: "expected a version such as 1.0.0".into(),
    })?;
    if version.len() > 32 {
        return Err(AuthError::Invalid {
            field: "appVersion",
            reason: "too long".into(),
        });
    }
    Ok(version.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_use_the_unambiguous_alphabet() {
        assert_eq!(CODE_ALPHABET.len(), 31);
        for forbidden in *b"0O1IL" {
            assert!(!CODE_ALPHABET.contains(&forbidden));
        }
        for _ in 0..200 {
            let code = generate_code();
            assert_eq!(code.len(), CODE_LEN);
            assert!(normalize_code(&code).is_some());
        }
    }

    #[test]
    fn normalization_accepts_human_input() {
        assert_eq!(normalize_code("k7m2-9qxd").as_deref(), Some("K7M29QXD"));
        assert_eq!(normalize_code(" K7M2 9QXD ").as_deref(), Some("K7M29QXD"));
        assert_eq!(normalize_code("K7M2-9QX"), None);
        assert_eq!(normalize_code("K7M2-9QX0"), None);
        assert_eq!(normalize_code("K7M2-9QXDD"), None);
        assert_eq!(format_code("K7M29QXD"), "K7M2-9QXD");
        assert!(normalize_code(DEV_PAIRING_CODE).is_some());
    }

    #[test]
    fn ipv6_is_rate_limited_per_64() {
        let a: IpAddr = "2001:db8:1:2:aaaa::1".parse().unwrap();
        let b: IpAddr = "2001:db8:1:2:bbbb::2".parse().unwrap();
        let c: IpAddr = "2001:db8:1:3::1".parse().unwrap();
        assert_eq!(rate_key(a), rate_key(b));
        assert_ne!(rate_key(a), rate_key(c));
        let mapped: IpAddr = "::ffff:10.0.0.1".parse().unwrap();
        assert_eq!(rate_key(mapped), "10.0.0.1".parse::<IpAddr>().unwrap());
    }

    #[test]
    fn tokens_are_32_random_bytes() {
        let a = generate_token();
        let b = generate_token();
        assert_ne!(a, b);
        assert_eq!(URL_SAFE_NO_PAD.decode(&a).unwrap().len(), 32);
        assert_eq!(hash_token(&a).len(), 64);
    }

    #[test]
    fn device_name_and_version_validation() {
        assert!(validate_device_name("  iPhone  ").is_ok_and(|n| n == "iPhone"));
        assert!(validate_device_name("").is_err());
        assert!(validate_device_name(&"x".repeat(101)).is_err());
        assert!(validate_device_name("a\u{0}b").is_err());
        assert!(validate_app_version("1.2.3").is_ok());
        assert!(validate_app_version("one").is_err());
    }
}
