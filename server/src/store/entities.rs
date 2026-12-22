//! SeaORM entities, one module per table. Columns mirror `migration`.

pub mod server_identity {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "server_identity")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: i32,
        pub server_id: String,
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod pairing_code {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "pairing_codes")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        #[sea_orm(unique)]
        pub code_hash: String,
        /// `startup`, `cli`, `dev` or the id of the device that asked for it.
        pub created_by: String,
        pub failed_attempts: i32,
        pub expires_at: DateTime,
        pub used_at: Option<DateTime>,
        pub created_at: DateTime,
        /// The profile the code leads to. Empty: a device of the owner.
        pub profile_id: Option<String>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod profile {
    use sea_orm::entity::prelude::*;

    /// One person of the installation. The owner is the row of
    /// [`crate::profiles::OWNER_PROFILE_ID`].
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "profiles")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        /// The name the person goes by. Empty: an owner who has given none.
        pub name: String,
        /// `owner` or `member`.
        pub role: String,
        /// The Jellyfin account a member signs in with.
        #[sea_orm(unique)]
        pub jellyfin_user_id: Option<String>,
        /// Last import of a member's watch history.
        pub jellyfin_synced_at: Option<DateTime>,
        /// Removed by the owner: its devices are revoked and it cannot sign in.
        pub removed_at: Option<DateTime>,
        pub created_at: DateTime,
        /// Declared by the owner as another profile of theirs.
        pub owners_own: bool,
        /// The name of the Jellyfin account linked to this profile.
        pub jellyfin_user_name: Option<String>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod device {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "devices")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        #[sea_orm(unique)]
        pub token_hash: String,
        /// The profile it belongs to.
        pub profile_id: String,
        pub name: String,
        pub platform: String,
        pub app_version: String,
        pub created_at: DateTime,
        pub last_seen_at: DateTime,
        pub revoked_at: Option<DateTime>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod setting {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "settings")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub key: String,
        /// JSON validated by the server. Never a secret.
        #[sea_orm(column_type = "Text")]
        pub value: String,
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod title {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "titles")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        /// `movie` or `tv`.
        pub media_type: String,
        pub tmdb_id: i32,
        /// Series only: what Sonarr identifies them by.
        pub tvdb_id: Option<i32>,
        pub imdb_id: Option<String>,
        /// In the language of the TMDB settings.
        #[sea_orm(column_type = "Text")]
        pub title: String,
        #[sea_orm(column_type = "Text", nullable)]
        pub original_title: Option<String>,
        pub year: Option<i32>,
        pub is_anime: bool,
        /// JSON list of genre names.
        #[sea_orm(column_type = "Text")]
        pub genres: String,
        pub runtime_minutes: Option<i32>,
        pub seasons: Option<i32>,
        pub episodes: Option<i32>,
        #[sea_orm(column_type = "Double", nullable)]
        pub tmdb_rating: Option<f64>,
        pub poster_path: Option<String>,
        #[sea_orm(column_type = "Text", nullable)]
        pub overview: Option<String>,
        /// A title still to come: when and where, as JSON. None once known to be out.
        #[sea_orm(column_type = "Text", nullable)]
        pub upcoming: Option<String>,
        pub fetched_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod tmdb_cache {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "tmdb_cache")]
    pub struct Model {
        /// SHA-256 of the TMDB path and its parameters. Never holds the key.
        #[sea_orm(primary_key, auto_increment = false)]
        pub key: String,
        /// JSON of what Askarr keeps from the answer.
        #[sea_orm(column_type = "Text")]
        pub body: String,
        pub expires_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod addition {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "additions")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        pub title_id: String,
        /// Empty for an addition made by hand.
        pub proposal_id: Option<String>,
        /// `radarr` or `sonarr`.
        pub service: String,
        /// Identifier of the film or series in Radarr or Sonarr.
        pub service_id: Option<i32>,
        /// `added` or `failed`.
        pub outcome: String,
        pub error_code: Option<String>,
        /// The profile that asked for it.
        pub profile_id: String,
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod conversation {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "conversations")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        /// Start of the first message; empty until then.
        #[sea_orm(column_type = "Text")]
        pub title: String,
        /// `claude` or `openai`.
        pub provider: String,
        pub model: String,
        /// Session of the agent program, to resume the conversation there.
        pub backend_session_id: Option<String>,
        /// The profile it belongs to.
        pub profile_id: String,
        /// `discussion`, or `review` for a review interview.
        pub kind: String,
        /// Review interview: the title it is about.
        pub title_id: Option<String>,
        pub created_at: DateTime,
        /// Last activity: what the purge looks at.
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod profile_preference {
    use sea_orm::entity::prelude::*;

    /// What a profile states of its own taste.
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "profile_preferences")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub profile_id: String,
        #[sea_orm(column_type = "Text")]
        pub about: String,
        /// Genre keys, as a JSON list.
        #[sea_orm(column_type = "Text")]
        pub liked_genres: String,
        #[sea_orm(column_type = "Text")]
        pub avoided_genres: String,
        /// `film`, `series`, `anime`, as a JSON list.
        #[sea_orm(column_type = "Text")]
        pub watches: String,
        /// `all`, `from10`, `from12`, `from16` or `adults`.
        pub audience: String,
        pub max_film_minutes: Option<i32>,
        pub films_from_year: Option<i32>,
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod profile_streaming {
    use sea_orm::entity::prelude::*;

    /// The streaming platforms a profile subscribes to, and the country it watches from.
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "profile_streaming")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub profile_id: String,
        /// Two-letter code; none: the country of the server's TMDB settings.
        pub country: Option<String>,
        pub only_mine: bool,
        /// Platform and country pairs, as a JSON list.
        #[sea_orm(column_type = "Text")]
        pub subscriptions: String,
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod watchlist_entry {
    use sea_orm::entity::prelude::*;

    /// A title a profile keeps to watch.
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "watchlist")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub profile_id: String,
        #[sea_orm(primary_key, auto_increment = false)]
        pub title_id: String,
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod conversation_participant {
    use sea_orm::entity::prelude::*;

    /// A profile invited to a conversation by the person who opened it.
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "conversation_participants")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub conversation_id: String,
        #[sea_orm(primary_key, auto_increment = false)]
        pub profile_id: String,
        pub created_at: DateTime,
        /// `pending`, `accepted` or `refused`.
        pub status: String,
        pub answered_at: Option<DateTime>,
    }

    pub const PENDING: &str = "pending";
    pub const ACCEPTED: &str = "accepted";
    pub const REFUSED: &str = "refused";

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod message {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "messages")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        pub conversation_id: String,
        /// `user` or `assistant`.
        pub role: String,
        #[sea_orm(column_type = "Text")]
        pub text: String,
        /// `streaming`, `complete`, `cancelled` or `error`.
        pub status: String,
        pub error_code: Option<String>,
        pub input_tokens: Option<i32>,
        pub output_tokens: Option<i32>,
        pub duration_ms: Option<i32>,
        /// Review interview: this answer is the review itself, not a question.
        pub review_draft: bool,
        pub created_at: DateTime,
        /// The profile that wrote a message of a person. Empty for an answer, and for a
        /// message written before conversations could be shared: the opener's.
        pub author_profile_id: Option<String>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod tool_call {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "tool_calls")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        pub message_id: String,
        pub name: String,
        /// JSON of what the model sent.
        #[sea_orm(column_type = "Text")]
        pub input: String,
        pub ok: bool,
        /// A few words for the app, such as `14 titles`.
        pub summary: Option<String>,
        pub duration_ms: Option<i32>,
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

/// A title a tool returned in a conversation: only those can be proposed there.
pub mod seen_title {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "seen_titles")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub conversation_id: String,
        #[sea_orm(primary_key, auto_increment = false)]
        pub media_type: String,
        #[sea_orm(primary_key, auto_increment = false)]
        pub tmdb_id: i32,
        pub first_seen_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod proposal {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "proposals")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        pub conversation_id: Option<String>,
        /// The answer of the agent that carries it.
        pub message_id: Option<String>,
        pub title_id: String,
        /// From 1 to 5.
        pub rank: i32,
        #[sea_orm(column_type = "Text")]
        pub reason: String,
        /// State in the library when the proposal was made.
        pub library_status: String,
        /// `proposed`, `adding`, `added`, `failed`, `dismissed` or `superseded`.
        pub status: String,
        /// The profile it was made for.
        pub profile_id: String,
        /// One episode of a series, when the proposal names one: its season, its number
        /// and its name.
        pub season: Option<i32>,
        pub episode: Option<i32>,
        pub episode_name: Option<String>,
        pub expires_at: DateTime,
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod fiche {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "fiches")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        /// One record per title and per profile.
        pub title_id: String,
        pub profile_id: String,
        /// Whole number from 1 to 10. Empty: not rated yet.
        pub rating: Option<i32>,
        #[sea_orm(column_type = "Text", nullable)]
        pub review: Option<String>,
        /// `watched` or `in_progress`.
        pub watch_status: String,
        pub watched_at: Option<DateTime>,
        pub episodes_watched: Option<i32>,
        /// `jellyfin` or `manual`.
        pub source: String,
        pub jellyfin_item_id: Option<String>,
        pub created_at: DateTime,
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod review_embedding {
    use sea_orm::entity::prelude::*;

    /// The vector of one review, with what it was computed from.
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "review_embeddings")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub fiche_id: String,
        /// `voyage` or `mistral`.
        pub provider: String,
        pub model: String,
        pub dimensions: i32,
        /// 32-bit floats, little-endian.
        pub vector: Vec<u8>,
        /// SHA-256 of the indexed text: a changed review is computed again.
        pub content_hash: String,
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod secret {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "secrets")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub key: String,
        pub nonce: Vec<u8>,
        pub ciphertext: Vec<u8>,
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod letterboxd_follow {
    use sea_orm::entity::prelude::*;

    /// A Letterboxd account a profile follows.
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "letterboxd_follows")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub profile_id: String,
        #[sea_orm(primary_key, auto_increment = false)]
        pub username: String,
        pub created_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod letterboxd_review {
    use sea_orm::entity::prelude::*;

    /// A review read from the public feed of a Letterboxd account.
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "letterboxd_reviews")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub guid: String,
        pub username: String,
        pub tmdb_id: i32,
        pub film_title: String,
        pub film_year: Option<i32>,
        /// Out of 10.
        pub rating: Option<i32>,
        #[sea_orm(column_type = "Text")]
        pub text: String,
        pub link: String,
        pub published_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}
