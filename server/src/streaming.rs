//! The streaming platforms a person subscribes to (docs/conception/01-produit.md, "Mes
//! abonnements").
//!
//! A subscription is a platform in a country: the same platform has another catalogue
//! elsewhere, and a person may watch a foreign one. Where a title is offered comes from
//! TMDB, which takes it from JustWatch. Every profile chooses its own; the agent is told
//! of them with each message, and the tools name the subscriptions a title is on.

use std::collections::{HashMap, HashSet};

use sea_orm::{DbErr, EntityTrait, Set, sea_query::OnConflict};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::task::JoinSet;
use utoipa::ToSchema;

use crate::{
    catalog::{Catalog, CatalogError},
    connectors::tmdb::{CountryOffers, MediaType, WatchProvider},
    settings::{SettingsError, SettingsStore, TmdbSettings},
    store::{self, Db, entities::profile_streaming},
};

pub const MAX_SUBSCRIPTIONS: usize = 60;
const LOGO_BASE_URL: &str = "https://image.tmdb.org/t/p/w92";

/// A platform in a country.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Subscription {
    /// TMDB's id of the platform, the same in every country.
    pub provider_id: i32,
    /// Two-letter code, such as `US`.
    pub country: String,
}

/// What a person chose. Everything is optional: by default they subscribe to nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StreamingChoice {
    /// Where the person watches from, as a two-letter code. None: the country of the
    /// server's TMDB settings.
    #[serde(default)]
    pub country: Option<String>,
    /// Propose only what the subscriptions include. Otherwise it only comes first.
    #[serde(default)]
    pub only_mine: bool,
    #[serde(default)]
    pub subscriptions: Vec<Subscription>,
}

/// A platform, as TMDB names it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StreamingPlatform {
    pub id: i32,
    pub name: String,
    pub logo_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Country {
    /// Two-letter code.
    pub code: String,
    /// In the language of the TMDB settings.
    pub name: String,
}

/// A subscription, with the platform's name and logo.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SubscribedPlatform {
    pub provider_id: i32,
    pub country: String,
    pub name: String,
    pub logo_url: Option<String>,
}

/// The subscriptions of a profile, as the app shows them.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StreamingView {
    /// Where the person watches from: the one they chose, or the server's.
    pub country: String,
    /// The person chose the country; otherwise it follows the server's settings.
    pub country_chosen: bool,
    pub only_mine: bool,
    pub subscriptions: Vec<SubscribedPlatform>,
}

/// How a platform offers a title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OfferKind {
    /// Included in a subscription.
    Subscription,
    Free,
    /// Free, with advertising.
    Ads,
    Rent,
    Buy,
}

impl OfferKind {
    /// Watched without paying for the title itself.
    fn included(self) -> bool {
        matches!(self, OfferKind::Subscription | OfferKind::Free | OfferKind::Ads)
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub provider_id: i32,
    pub name: String,
    pub logo_url: Option<String>,
    pub kind: OfferKind,
    /// Two-letter code.
    pub country: String,
    /// Included in one of the person's subscriptions.
    pub mine: bool,
}

/// Where a person can watch a title.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WatchOptions {
    /// Where the person watches from.
    pub country: String,
    /// TMDB's page of the offers in that country.
    pub link: Option<String>,
    /// The person's subscriptions first, those of other countries included, then the
    /// other offers of their country.
    pub offers: Vec<Offer>,
}

#[derive(Debug, Error)]
pub enum StreamingError {
    #[error("{field}: {reason}")]
    Invalid { field: &'static str, reason: String },
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    Db(#[from] DbErr),
}

fn is_country(code: &str) -> bool {
    code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase())
}

/// A name to sort by: lower case, without the accents of Latin letters.
fn sort_key(name: &str) -> String {
    const ACCENTED: &str = "àáâãäåçèéêëìíîïñòóôõöùúûüýÿ";
    const PLAIN: &str = "aaaaaaceeeeiiiinooooouuuuyy";
    name.to_lowercase()
        .chars()
        .map(|c| {
            ACCENTED
                .chars()
                .position(|a| a == c)
                .and_then(|i| PLAIN.chars().nth(i))
                .unwrap_or(c)
        })
        .collect()
}

fn logo_url(path: Option<&str>) -> Option<String> {
    path.map(|path| format!("{LOGO_BASE_URL}{path}"))
}

impl StreamingChoice {
    /// The same, checked, without a subscription twice.
    fn checked(self) -> Result<Self, StreamingError> {
        let invalid = |field: &'static str, reason: String| StreamingError::Invalid { field, reason };
        if self.country.as_deref().is_some_and(|code| !is_country(code)) {
            return Err(invalid("country", "expected a country code such as FR".into()));
        }
        let mut subscriptions: Vec<Subscription> = Vec::with_capacity(self.subscriptions.len());
        for subscription in self.subscriptions {
            if subscription.provider_id <= 0 || !is_country(&subscription.country) {
                return Err(invalid(
                    "subscriptions",
                    "expected a platform id and a country code such as FR".into(),
                ));
            }
            if !subscriptions.contains(&subscription) {
                subscriptions.push(subscription);
            }
        }
        if subscriptions.len() > MAX_SUBSCRIPTIONS {
            return Err(invalid("subscriptions", format!("at most {MAX_SUBSCRIPTIONS}")));
        }
        Ok(Self {
            subscriptions,
            ..self
        })
    }
}

/// The offers of one country, each platform once, the cheapest way first.
fn offers_in(offers: &CountryOffers) -> Vec<(OfferKind, &WatchProvider)> {
    let kinds = [
        (OfferKind::Subscription, &offers.flatrate),
        (OfferKind::Free, &offers.free),
        (OfferKind::Ads, &offers.ads),
        (OfferKind::Rent, &offers.rent),
        (OfferKind::Buy, &offers.buy),
    ];
    let mut seen = HashSet::new();
    let mut listed = Vec::new();
    for (kind, providers) in kinds {
        for provider in providers {
            if seen.insert(provider.provider_id) {
                listed.push((kind, provider));
            }
        }
    }
    listed
}

/// How a subscription includes a title, if it does.
fn including<'a>(
    subscription: &Subscription,
    by_country: &'a HashMap<String, CountryOffers>,
) -> Option<(OfferKind, &'a WatchProvider)> {
    offers_in(by_country.get(&subscription.country)?)
        .into_iter()
        .find(|(kind, provider)| kind.included() && provider.provider_id == subscription.provider_id)
}

/// Where a title can be watched, for someone in `country` with these subscriptions.
fn watch_options(
    country: &str,
    subscriptions: &[Subscription],
    by_country: &HashMap<String, CountryOffers>,
) -> WatchOptions {
    let offer = |kind: OfferKind, provider: &WatchProvider, country: &str, mine: bool| Offer {
        provider_id: provider.provider_id,
        name: provider.provider_name.clone(),
        logo_url: logo_url(provider.logo_path.as_deref()),
        kind,
        country: country.to_owned(),
        mine,
    };
    let home = by_country.get(country);
    let mut mine = Vec::new();
    let mut others = Vec::new();
    for (kind, provider) in home.map(offers_in).unwrap_or_default() {
        let is_mine = kind.included()
            && subscriptions
                .iter()
                .any(|sub| sub.provider_id == provider.provider_id && sub.country == country);
        let listed = offer(kind, provider, country, is_mine);
        if is_mine {
            mine.push(listed);
        } else {
            others.push(listed);
        }
    }
    // Subscriptions of other countries: only when they include the title.
    for subscription in subscriptions.iter().filter(|sub| sub.country != country) {
        if let Some((kind, provider)) = including(subscription, by_country) {
            mine.push(offer(kind, provider, &subscription.country, true));
        }
    }
    mine.extend(others);
    WatchOptions {
        country: country.to_owned(),
        link: home.and_then(|home| home.link.clone()),
        offers: mine,
    }
}

/// The subscriptions that include a title, such as `Netflix (US)`.
/// A subscription that includes a title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OnSubscription {
    pub provider_id: i32,
    /// Two-letter code.
    pub country: String,
    pub name: String,
}

impl OnSubscription {
    /// As the model reads it, such as `Netflix (US)`.
    pub fn label(&self) -> String {
        format!("{} ({})", self.name, self.country)
    }
}

/// The subscriptions that include a title.
fn included_in(
    subscriptions: &[Subscription],
    by_country: &HashMap<String, CountryOffers>,
) -> Vec<OnSubscription> {
    let mut found: Vec<OnSubscription> = Vec::new();
    for subscription in subscriptions {
        if let Some((_, provider)) = including(subscription, by_country) {
            let on = OnSubscription {
                provider_id: provider.provider_id,
                country: subscription.country.clone(),
                name: provider.provider_name.clone(),
            };
            if !found.contains(&on) {
                found.push(on);
            }
        }
    }
    found
}

#[derive(Clone)]
pub struct Streaming {
    db: Db,
    catalog: Catalog,
    settings: SettingsStore,
}

impl Streaming {
    pub fn new(db: Db, catalog: Catalog, settings: SettingsStore) -> Self {
        Self {
            db,
            catalog,
            settings,
        }
    }

    /// What a profile chose; nothing when it chose nothing.
    pub async fn of(&self, profile_id: &str) -> Result<StreamingChoice, DbErr> {
        let Some(row) = profile_streaming::Entity::find_by_id(profile_id)
            .one(&self.db)
            .await?
        else {
            return Ok(StreamingChoice::default());
        };
        Ok(StreamingChoice {
            country: row.country,
            only_mine: row.only_mine,
            subscriptions: store::json_list(&row.subscriptions, "streaming subscriptions"),
        })
    }

    /// Where a person watches from: their choice, or the server's country.
    async fn country_of(&self, choice: &StreamingChoice) -> Result<String, SettingsError> {
        match &choice.country {
            Some(country) => Ok(country.clone()),
            None => Ok(self.settings.load::<TmdbSettings>().await?.region),
        }
    }

    /// Names and logos of the platforms of some countries. A country TMDB cannot list
    /// right now leaves its platforms unnamed.
    async fn names(
        &self,
        subscriptions: &[Subscription],
    ) -> HashMap<(String, i32), (String, Option<String>)> {
        let mut countries: Vec<&str> = subscriptions.iter().map(|sub| sub.country.as_str()).collect();
        countries.sort_unstable();
        countries.dedup();
        let mut names = HashMap::new();
        for country in countries {
            match self.catalog.watch_platforms(country).await {
                Ok(platforms) => {
                    for platform in platforms {
                        names.insert(
                            (country.to_owned(), platform.provider_id),
                            (platform.provider_name, logo_url(platform.logo_path.as_deref())),
                        );
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, country, "the platforms of a country could not be listed");
                }
            }
        }
        names
    }

    /// The subscriptions of a profile, named.
    pub async fn view(&self, profile_id: &str) -> Result<StreamingView, StreamingError> {
        let choice = self.of(profile_id).await?;
        self.shown(choice).await
    }

    async fn shown(&self, choice: StreamingChoice) -> Result<StreamingView, StreamingError> {
        let country = self.country_of(&choice).await?;
        let names = self.names(&choice.subscriptions).await;
        let subscriptions = choice
            .subscriptions
            .into_iter()
            .map(|sub| {
                let (name, logo_url) = names
                    .get(&(sub.country.clone(), sub.provider_id))
                    .cloned()
                    .unwrap_or_else(|| (format!("#{}", sub.provider_id), None));
                SubscribedPlatform {
                    provider_id: sub.provider_id,
                    country: sub.country,
                    name,
                    logo_url,
                }
            })
            .collect();
        Ok(StreamingView {
            country,
            country_chosen: choice.country.is_some(),
            only_mine: choice.only_mine,
            subscriptions,
        })
    }

    /// Replaces what a profile chose.
    pub async fn save(
        &self,
        profile_id: &str,
        choice: StreamingChoice,
    ) -> Result<StreamingView, StreamingError> {
        let choice = choice.checked()?;
        let row = profile_streaming::ActiveModel {
            profile_id: Set(profile_id.to_owned()),
            country: Set(choice.country.clone()),
            only_mine: Set(choice.only_mine),
            subscriptions: Set(serde_json::to_string(&choice.subscriptions).unwrap_or_else(|_| "[]".into())),
            updated_at: Set(store::now()),
        };
        // One statement: two first saves at once must not both insert.
        profile_streaming::Entity::insert(row)
            .on_conflict(
                OnConflict::column(profile_streaming::Column::ProfileId)
                    .update_columns([
                        profile_streaming::Column::Country,
                        profile_streaming::Column::OnlyMine,
                        profile_streaming::Column::Subscriptions,
                        profile_streaming::Column::UpdatedAt,
                    ])
                    .to_owned(),
            )
            .exec_without_returning(&self.db)
            .await?;
        self.shown(choice).await
    }

    /// The countries TMDB knows the platforms of, by name.
    pub async fn countries(&self) -> Result<Vec<Country>, StreamingError> {
        let mut countries: Vec<Country> = self
            .catalog
            .watch_regions()
            .await?
            .into_iter()
            .filter(|region| is_country(&region.iso_3166_1))
            .map(|region| Country {
                name: region
                    .native_name
                    .or(region.english_name)
                    .unwrap_or_else(|| region.iso_3166_1.clone()),
                code: region.iso_3166_1,
            })
            .collect();
        countries.sort_by_key(|country| sort_key(&country.name));
        Ok(countries)
    }

    /// The platforms of a country, the most watched first.
    pub async fn platforms(&self, country: &str) -> Result<Vec<StreamingPlatform>, StreamingError> {
        if !is_country(country) {
            return Err(StreamingError::Invalid {
                field: "country",
                reason: "expected a country code such as FR".into(),
            });
        }
        Ok(self
            .catalog
            .watch_platforms(country)
            .await?
            .into_iter()
            .map(|provider| StreamingPlatform {
                id: provider.provider_id,
                name: provider.provider_name,
                logo_url: logo_url(provider.logo_path.as_deref()),
            })
            .collect())
    }

    /// Where a profile can watch a title.
    pub async fn options(
        &self,
        profile_id: &str,
        media_type: MediaType,
        tmdb_id: i32,
    ) -> Result<WatchOptions, StreamingError> {
        let choice = self.of(profile_id).await?;
        let country = self.country_of(&choice).await?;
        let by_country = self.catalog.title_offers(media_type, tmdb_id).await?;
        Ok(watch_options(&country, &choice.subscriptions, &by_country))
    }

    /// For each title, the subscriptions of these profiles that include it. Titles on
    /// none are left out, and nothing is asked of TMDB when nobody subscribes to anything.
    pub async fn included(
        &self,
        profile_ids: &[&str],
        titles: &[(MediaType, i32)],
    ) -> Result<HashMap<(MediaType, i32), Vec<OnSubscription>>, DbErr> {
        let mut subscriptions: Vec<Subscription> = Vec::new();
        for profile_id in profile_ids {
            for sub in self.of(profile_id).await?.subscriptions {
                if !subscriptions.contains(&sub) {
                    subscriptions.push(sub);
                }
            }
        }
        let mut found = HashMap::new();
        if subscriptions.is_empty() {
            return Ok(found);
        }
        let mut lookups = JoinSet::new();
        let mut read = Vec::new();
        for &(media_type, tmdb_id) in titles {
            // A few at a time: a long list would flood TMDB.
            if lookups.len() >= crate::catalog::LOOKUPS_AT_ONCE {
                read.extend(lookups.join_next().await.and_then(Result::ok));
            }
            let catalog = self.catalog.clone();
            lookups.spawn(async move {
                let offers = catalog.title_offers(media_type, tmdb_id).await;
                ((media_type, tmdb_id), offers)
            });
        }
        while let Some(done) = lookups.join_next().await {
            read.extend(done.ok());
        }
        for (key, offers) in read {
            match offers {
                Ok(by_country) => {
                    let names = included_in(&subscriptions, &by_country);
                    if !names.is_empty() {
                        found.insert(key, names);
                    }
                }
                // A title TMDB cannot tell about is said to be on nothing.
                Err(error) => tracing::warn!(%error, "the offers of a title could not be read"),
            }
        }
        Ok(found)
    }

    /// What the model is told with a message, in one line. `who`: the name of the
    /// person in a conversation for several people. None when they subscribe to nothing.
    pub async fn note(&self, profile_id: &str, who: Option<&str>) -> Result<Option<String>, DbErr> {
        let choice = self.of(profile_id).await?;
        if choice.subscriptions.is_empty() {
            return Ok(None);
        }
        let names = self.names(&choice.subscriptions).await;
        let listed: Vec<String> = choice
            .subscriptions
            .iter()
            .map(|sub| {
                let name = names.get(&(sub.country.clone(), sub.provider_id)).map_or_else(
                    || format!("platform {}", sub.provider_id),
                    |(name, _)| name.clone(),
                );
                format!("{name} ({})", sub.country)
            })
            .collect();
        Ok(Some(note_line(&listed, choice.only_mine, who)))
    }
}

fn note_line(listed: &[String], only_mine: bool, who: Option<&str>) -> String {
    let rule = if only_mine {
        "propose only titles they include"
    } else {
        "titles they include come first; others may follow"
    };
    let whose = who.unwrap_or("the person");
    format!(
        "[Streaming subscriptions of {whose}: {}. The tools list the subscriptions a title is included in under `streaming`: {rule}]",
        listed.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(id: i32, name: &str) -> WatchProvider {
        WatchProvider {
            provider_id: id,
            provider_name: name.into(),
            logo_path: Some(format!("/{id}.png")),
            display_priority: Some(id),
        }
    }

    fn sub(provider_id: i32, country: &str) -> Subscription {
        Subscription {
            provider_id,
            country: country.into(),
        }
    }

    fn offers() -> HashMap<String, CountryOffers> {
        HashMap::from([
            (
                "FR".to_owned(),
                CountryOffers {
                    link: Some("https://www.themoviedb.org/movie/1/watch?locale=FR".into()),
                    flatrate: vec![provider(381, "Canal+")],
                    rent: vec![provider(2, "Apple TV"), provider(381, "Canal+")],
                    buy: vec![provider(2, "Apple TV")],
                    ..CountryOffers::default()
                },
            ),
            (
                "US".to_owned(),
                CountryOffers {
                    flatrate: vec![provider(8, "Netflix")],
                    ..CountryOffers::default()
                },
            ),
        ])
    }

    #[test]
    fn the_subscriptions_come_first_those_abroad_included() {
        let options = watch_options("FR", &[sub(8, "US"), sub(8, "FR")], &offers());
        let listed: Vec<(&str, &str, OfferKind, bool)> = options
            .offers
            .iter()
            .map(|offer| {
                (
                    offer.name.as_str(),
                    offer.country.as_str(),
                    offer.kind,
                    offer.mine,
                )
            })
            .collect();
        assert_eq!(
            listed,
            vec![
                ("Netflix", "US", OfferKind::Subscription, true),
                ("Canal+", "FR", OfferKind::Subscription, false),
                ("Apple TV", "FR", OfferKind::Rent, false),
            ]
        );
        assert_eq!(options.country, "FR");
        assert!(options.link.is_some());
        assert_eq!(
            options.offers[0].logo_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w92/8.png")
        );
    }

    #[test]
    fn a_platform_that_only_rents_is_not_included() {
        let options = watch_options("FR", &[sub(2, "FR")], &offers());
        assert!(options.offers.iter().all(|offer| !offer.mine));
        assert!(included_in(&[sub(2, "FR")], &offers()).is_empty());
        let labels: Vec<String> = included_in(&[sub(381, "FR"), sub(8, "US"), sub(8, "FR")], &offers())
            .iter()
            .map(OnSubscription::label)
            .collect();
        assert_eq!(labels, vec!["Canal+ (FR)".to_owned(), "Netflix (US)".to_owned()]);
    }

    #[test]
    fn the_note_says_the_rule() {
        let listed = vec!["Netflix (FR)".to_owned(), "Netflix (US)".to_owned()];
        assert_eq!(
            note_line(&listed, false, None),
            "[Streaming subscriptions of the person: Netflix (FR), Netflix (US). The tools list the \
             subscriptions a title is included in under `streaming`: titles they include come first; \
             others may follow]"
        );
        assert!(
            note_line(&listed, true, Some("Camille")).starts_with("[Streaming subscriptions of Camille:")
        );
        assert!(note_line(&listed, true, None).ends_with("propose only titles they include]"));
    }

    #[test]
    fn accents_do_not_change_the_order() {
        assert_eq!(sort_key("États-Unis"), "etats-unis");
        assert!(sort_key("États-Unis") < sort_key("France"));
    }

    #[test]
    fn what_is_saved_is_checked() {
        let twice = StreamingChoice {
            subscriptions: vec![sub(8, "FR"), sub(8, "FR"), sub(8, "US")],
            ..StreamingChoice::default()
        }
        .checked()
        .unwrap();
        assert_eq!(twice.subscriptions, vec![sub(8, "FR"), sub(8, "US")]);
        let bad_country = StreamingChoice {
            country: Some("fr".into()),
            ..StreamingChoice::default()
        };
        assert!(bad_country.checked().is_err());
        let bad_sub = StreamingChoice {
            subscriptions: vec![sub(8, "FRA")],
            ..StreamingChoice::default()
        };
        assert!(bad_sub.checked().is_err());
        let too_many = StreamingChoice {
            subscriptions: (1..=MAX_SUBSCRIPTIONS as i32 + 1)
                .map(|id| sub(id, "FR"))
                .collect(),
            ..StreamingChoice::default()
        };
        assert!(too_many.checked().is_err());
    }
}
