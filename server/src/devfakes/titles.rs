//! The titles the fakes know. One list feeds the fake TMDB and the lookups of the fake
//! Radarr and Sonarr, so that the three agree.

use serde_json::{Value, json};

use crate::connectors::tmdb::MediaType;

#[derive(Debug)]
pub(super) struct FakeTitle {
    pub media_type: MediaType,
    pub tmdb_id: i32,
    /// Series only: what Sonarr identifies them by.
    pub tvdb_id: i32,
    pub title: &'static str,
    pub original_title: &'static str,
    pub original_language: &'static str,
    pub origin_country: &'static str,
    pub year: i32,
    pub genre_ids: &'static [i32],
    /// Films: minutes.
    pub runtime: i32,
    pub seasons: i32,
    pub episodes: i32,
    pub rating: f64,
    pub overview: &'static str,
    /// Director of a film or of an anime, creator of another series.
    pub director: &'static str,
    /// Actor and character.
    pub cast: &'static [(&'static str, &'static str)],
}

pub(super) const MOVIE_GENRES: &[(i32, &str)] = &[
    (28, "Action"),
    (12, "Aventure"),
    (16, "Animation"),
    (35, "Comédie"),
    (80, "Crime"),
    (18, "Drame"),
    (10751, "Familial"),
    (14, "Fantastique"),
    (9648, "Mystère"),
    (878, "Science-Fiction"),
    (53, "Thriller"),
];

pub(super) const TV_GENRES: &[(i32, &str)] = &[
    (10759, "Action & Adventure"),
    (16, "Animation"),
    (35, "Comédie"),
    (80, "Crime"),
    (18, "Drame"),
    (9648, "Mystère"),
    (10765, "Science-Fiction & Fantastique"),
];

pub(super) const CATALOGUE: &[FakeTitle] = &[
    FakeTitle {
        media_type: MediaType::Movie,
        tmdb_id: 603,
        tvdb_id: 0,
        title: "Matrix",
        original_title: "The Matrix",
        original_language: "en",
        origin_country: "US",
        year: 1999,
        genre_ids: &[28, 878],
        runtime: 136,
        seasons: 0,
        episodes: 0,
        rating: 8.2,
        overview: "Un programmeur découvre que le monde qu'il connaît est une simulation.",
        director: "Lana Wachowski",
        cast: &[("Keanu Reeves", "Neo"), ("Carrie-Anne Moss", "Trinity")],
    },
    FakeTitle {
        media_type: MediaType::Movie,
        tmdb_id: 329_865,
        tvdb_id: 0,
        title: "Premier Contact",
        original_title: "Arrival",
        original_language: "en",
        origin_country: "US",
        year: 2016,
        genre_ids: &[18, 878, 9648],
        runtime: 116,
        seasons: 0,
        episodes: 0,
        rating: 7.6,
        overview: "Une linguiste est chargée de comprendre la langue de visiteurs venus d'ailleurs.",
        director: "Denis Villeneuve",
        cast: &[("Amy Adams", "Louise Banks"), ("Jeremy Renner", "Ian Donnelly")],
    },
    FakeTitle {
        media_type: MediaType::Movie,
        tmdb_id: 129,
        tvdb_id: 0,
        title: "Le Voyage de Chihiro",
        original_title: "千と千尋の神隠し",
        original_language: "ja",
        origin_country: "JP",
        year: 2001,
        genre_ids: &[16, 10751, 14],
        runtime: 125,
        seasons: 0,
        episodes: 0,
        rating: 8.5,
        overview: "Une fillette se retrouve dans un monde d'esprits et doit y sauver ses parents.",
        director: "Hayao Miyazaki",
        cast: &[("Rumi Hiiragi", "Chihiro (voix)"), ("Miyu Irino", "Haku (voix)")],
    },
    FakeTitle {
        media_type: MediaType::Movie,
        tmdb_id: 27_205,
        tvdb_id: 0,
        title: "Inception",
        original_title: "Inception",
        original_language: "en",
        origin_country: "US",
        year: 2010,
        genre_ids: &[28, 878, 12],
        runtime: 148,
        seasons: 0,
        episodes: 0,
        rating: 8.4,
        overview: "Un voleur qui s'introduit dans les rêves doit y implanter une idée.",
        director: "Christopher Nolan",
        cast: &[("Leonardo DiCaprio", "Cobb"), ("Elliot Page", "Ariadne")],
    },
    FakeTitle {
        media_type: MediaType::Movie,
        tmdb_id: 496_243,
        tvdb_id: 0,
        title: "Parasite",
        original_title: "기생충",
        original_language: "ko",
        origin_country: "KR",
        year: 2019,
        genre_ids: &[35, 53, 18],
        runtime: 133,
        seasons: 0,
        episodes: 0,
        rating: 8.5,
        overview: "Une famille sans le sou s'installe peu à peu chez une famille fortunée.",
        director: "Bong Joon-ho",
        cast: &[("Song Kang-ho", "Kim Ki-taek"), ("Choi Woo-shik", "Kim Ki-woo")],
    },
    FakeTitle {
        media_type: MediaType::Tv,
        tmdb_id: 30_991,
        tvdb_id: 76_885,
        title: "Cowboy Bebop",
        original_title: "カウボーイビバップ",
        original_language: "ja",
        origin_country: "JP",
        year: 1998,
        genre_ids: &[16, 10759, 10765],
        runtime: 0,
        seasons: 1,
        episodes: 26,
        rating: 8.5,
        overview: "En 2071, des chasseurs de primes parcourent le système solaire à bord du Bebop.",
        director: "Shinichirō Watanabe",
        cast: &[
            ("Kōichi Yamadera", "Spike Spiegel (voix)"),
            ("Megumi Hayashibara", "Faye Valentine (voix)"),
        ],
    },
    FakeTitle {
        media_type: MediaType::Tv,
        tmdb_id: 1396,
        tvdb_id: 81_189,
        title: "Breaking Bad",
        original_title: "Breaking Bad",
        original_language: "en",
        origin_country: "US",
        year: 2008,
        genre_ids: &[18, 80],
        runtime: 0,
        seasons: 5,
        episodes: 62,
        rating: 8.9,
        overview: "Un professeur de chimie malade se lance dans la fabrication de drogue.",
        director: "Vince Gilligan",
        cast: &[
            ("Bryan Cranston", "Walter White"),
            ("Aaron Paul", "Jesse Pinkman"),
        ],
    },
    FakeTitle {
        media_type: MediaType::Tv,
        tmdb_id: 1399,
        tvdb_id: 121_361,
        title: "Game of Thrones",
        original_title: "Game of Thrones",
        original_language: "en",
        origin_country: "US",
        year: 2011,
        genre_ids: &[10765, 18, 10759],
        runtime: 0,
        seasons: 8,
        episodes: 73,
        rating: 8.5,
        overview: "Plusieurs familles nobles se disputent le trône des Sept Couronnes.",
        director: "David Benioff",
        cast: &[
            ("Emilia Clarke", "Daenerys Targaryen"),
            ("Kit Harington", "Jon Snow"),
        ],
    },
    FakeTitle {
        media_type: MediaType::Tv,
        tmdb_id: 95_479,
        tvdb_id: 377_543,
        title: "Jujutsu Kaisen",
        original_title: "呪術廻戦",
        original_language: "ja",
        origin_country: "JP",
        year: 2020,
        genre_ids: &[16, 10759, 10765],
        runtime: 0,
        seasons: 2,
        episodes: 47,
        rating: 8.6,
        overview: "Un lycéen avale une relique maudite et rejoint une école d'exorcistes.",
        director: "Sunghoo Park",
        cast: &[
            ("Junya Enoki", "Yuji Itadori (voix)"),
            ("Yuichi Nakamura", "Satoru Gojo (voix)"),
        ],
    },
    FakeTitle {
        media_type: MediaType::Tv,
        tmdb_id: 66_732,
        tvdb_id: 305_288,
        title: "Stranger Things",
        original_title: "Stranger Things",
        original_language: "en",
        origin_country: "US",
        year: 2016,
        genre_ids: &[18, 10765, 9648],
        runtime: 0,
        seasons: 4,
        episodes: 34,
        rating: 8.6,
        overview: "Dans une petite ville, la disparition d'un garçon révèle des expériences secrètes.",
        director: "Matt Duffer",
        cast: &[("Millie Bobby Brown", "Eleven"), ("David Harbour", "Jim Hopper")],
    },
    FakeTitle {
        media_type: MediaType::Tv,
        tmdb_id: 60_625,
        tvdb_id: 275_274,
        title: "Rick et Morty",
        original_title: "Rick and Morty",
        original_language: "en",
        origin_country: "US",
        year: 2013,
        genre_ids: &[16, 35, 10765, 10759],
        runtime: 0,
        seasons: 7,
        episodes: 71,
        rating: 8.7,
        overview: "Un savant alcoolique entraîne son petit-fils dans des aventures entre les dimensions.",
        director: "Dan Harmon",
        cast: &[
            ("Justin Roiland", "Rick Sanchez (voix)"),
            ("Chris Parnell", "Jerry Smith (voix)"),
        ],
    },
];

pub(super) fn find(media_type: MediaType, tmdb_id: i32) -> Option<&'static FakeTitle> {
    CATALOGUE
        .iter()
        .find(|t| t.media_type == media_type && t.tmdb_id == tmdb_id)
}

impl FakeTitle {
    /// Whether the title or the original title contains `text`, already in lower case.
    pub fn matches(&self, text: &str) -> bool {
        self.title.to_lowercase().contains(text) || self.original_title.to_lowercase().contains(text)
    }

    fn date(&self) -> String {
        format!("{}-01-01", self.year)
    }

    fn imdb_id(&self) -> String {
        format!("tt{:07}", self.tmdb_id)
    }

    /// Episodes of the first season, the only one Askarr asks Sonarr to monitor.
    pub fn first_season_episodes(&self) -> i32 {
        (self.episodes / self.seasons.max(1)).max(1)
    }

    /// As a result of a TMDB search. Searches on both kinds also give the media type.
    pub fn search_result(&self, with_media_type: bool) -> Value {
        let mut result = match self.media_type {
            MediaType::Movie => json!({
                "id": self.tmdb_id,
                "title": self.title,
                "original_title": self.original_title,
                "release_date": self.date(),
            }),
            MediaType::Tv => json!({
                "id": self.tmdb_id,
                "name": self.title,
                "original_name": self.original_title,
                "first_air_date": self.date(),
                "origin_country": [self.origin_country],
            }),
        };
        result["genre_ids"] = json!(self.genre_ids);
        result["original_language"] = json!(self.original_language);
        result["vote_average"] = json!(self.rating);
        result["poster_path"] = Value::Null;
        result["overview"] = json!(self.overview);
        if with_media_type {
            result["media_type"] = json!(self.media_type.as_str());
        }
        result
    }

    /// As the detail TMDB gives with `append_to_response=external_ids,credits`.
    pub fn details(&self) -> Value {
        let names = match self.media_type {
            MediaType::Movie => MOVIE_GENRES,
            MediaType::Tv => TV_GENRES,
        };
        let genres: Vec<Value> = self
            .genre_ids
            .iter()
            .filter_map(|id| names.iter().find(|(known, _)| known == id))
            .map(|(id, name)| json!({ "id": id, "name": name }))
            .collect();
        let cast: Vec<Value> = self
            .cast
            .iter()
            .enumerate()
            .map(|(order, (name, character))| json!({ "name": name, "character": character, "order": order }))
            .collect();
        // TMDB lists no creator for an anime: its direction is in the crew.
        let is_anime = self.origin_country == "JP";
        let (created_by, job) = match self.media_type {
            MediaType::Movie => (json!([]), "Director"),
            MediaType::Tv if is_anime => (json!([]), "Series Director"),
            MediaType::Tv => (json!([{ "name": self.director }]), "Executive Producer"),
        };
        let mut details = self.search_result(false);
        details["genres"] = json!(genres);
        details["origin_country"] = json!([self.origin_country]);
        details["credits"] = json!({ "cast": cast, "crew": [{ "name": self.director, "job": job }] });
        details["created_by"] = created_by;
        match self.media_type {
            MediaType::Movie => {
                details["runtime"] = json!(self.runtime);
                details["imdb_id"] = json!(self.imdb_id());
                details["external_ids"] = json!({ "imdb_id": self.imdb_id() });
            }
            MediaType::Tv => {
                details["number_of_seasons"] = json!(self.seasons);
                details["number_of_episodes"] = json!(self.episodes);
                details["external_ids"] = json!({ "imdb_id": self.imdb_id(), "tvdb_id": self.tvdb_id });
            }
        }
        details
    }

    /// As Radarr's or Sonarr's own record of the title, the base of an addition.
    pub fn lookup(&self) -> Value {
        match self.media_type {
            MediaType::Movie => json!({
                "title": self.original_title,
                "tmdbId": self.tmdb_id,
                "imdbId": self.imdb_id(),
                "year": self.year,
                "runtime": self.runtime,
                "titleSlug": self.tmdb_id.to_string(),
                "images": [],
                "monitored": false,
                "hasFile": false,
                "qualityProfileId": 0,
                "minimumAvailability": "announced",
            }),
            MediaType::Tv => {
                let seasons: Vec<Value> = (1..=self.seasons)
                    .map(|number| json!({ "seasonNumber": number, "monitored": true }))
                    .collect();
                json!({
                    "title": self.original_title,
                    "tvdbId": self.tvdb_id,
                    "tmdbId": self.tmdb_id,
                    "imdbId": self.imdb_id(),
                    "year": self.year,
                    "titleSlug": self.tvdb_id.to_string(),
                    "images": [],
                    "seasons": seasons,
                    "monitored": false,
                    // Sonarr answers "standard" even for an anime.
                    "seriesType": "standard",
                    "languageProfileId": 1,
                    "qualityProfileId": 0,
                })
            }
        }
    }
}
