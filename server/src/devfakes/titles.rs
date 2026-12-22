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
    /// Actor, character and portrait.
    pub cast: &'static [(&'static str, &'static str, &'static str)],
    /// The pictures are those of TMDB, so that the development app shows real ones.
    pub poster: &'static str,
    pub backdrop: &'static str,
    /// Other wide pictures.
    pub stills: &'static [&'static str],
    pub tagline: &'static str,
    pub votes: i32,
    /// YouTube key, name and language of the trailer.
    pub trailer: (&'static str, &'static str, &'static str),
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
        cast: &[
            ("Keanu Reeves", "Neo", "/8RZLOyYGsoRe9p44q3xin9QkMHv.jpg"),
            ("Carrie-Anne Moss", "Trinity", "/9zya72vRZYBQILfetACsnmCBgdj.jpg"),
        ],
        poster: "/pEoqbqtLc4CcwDUDqxmEDSWpWTZ.jpg",
        backdrop: "/tlm8UkiQsitc8rSuIAscQDCnP8d.jpg",
        stills: &[
            "/lrtSb1skJayPydZk0OSMAKjBOVe.jpg",
            "/ncEsesgOJDNrTUED89hYbA117wo.jpg",
            "/8K9qHeM6G6QjQN0C5XKFGvK5lzM.jpg",
            "/fNG7i7RqMErkcqhohV2a6cV1Ehy.jpg",
        ],
        tagline: "Croire à l'incroyable.",
        votes: 29408,
        trailer: (
            "8xx91zoASLY",
            "MATRIX - Bande Annonce Officielle (VF) - Keanu Reeves / Laurence Fishburne / Wachowski",
            "fr",
        ),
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
        cast: &[
            ("Amy Adams", "Louise Banks", "/gn0K6c6d1L6qQrRc86iL8uyIqiF.jpg"),
            (
                "Jeremy Renner",
                "Ian Donnelly",
                "/yB84D1neTYXfWBaV0QOE9RF2VCu.jpg",
            ),
        ],
        poster: "/mSgYBWMybY9Ug4ZnCGsttPIjUx7.jpg",
        backdrop: "/8MUZz7oPXQftFTslZpRP3CVMOoq.jpg",
        stills: &[
            "/r8FD6CC3GgjWaGVkZh00AcedfpA.jpg",
            "/uKPbFF08QkRMvIAsgCh1soeyPhZ.jpg",
            "/iTyh3hqTUjiRqQo8Uz1w1KtQti9.jpg",
            "/hNCqkXbWd40eftqSdjq8TmV7Mqr.jpg",
        ],
        tagline: "Pourquoi sont-ils ici ?",
        votes: 20296,
        trailer: ("kSeYBK2KyZY", "Premier Contact - Bande Annonce 2 VOST", "fr"),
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
        cast: &[
            (
                "Rumi Hiiragi",
                "Chihiro (voix)",
                "/nTKM4GgfkrZvAOFL55uhEuckt7M.jpg",
            ),
            ("Miyu Irino", "Haku (voix)", "/8qEEhHUObNvGQr4e6eqLu5z4qTz.jpg"),
        ],
        poster: "/12TAqK0AUgdcYE9ZYZ9r7ASbH5Q.jpg",
        backdrop: "/m4TUa2ciEWSlk37rOsjiSIvZDXE.jpg",
        stills: &[
            "/dyJvKsNs2KP8qQnAXbRwDjblViy.jpg",
            "/bVggfCvAPnFalIctxgpaCRTF97z.jpg",
            "/hZth9NCeXvvO7Xi98d8q34e1Ier.jpg",
            "/6oaL4DP75yABrd5EbC4H2zq5ghc.jpg",
        ],
        tagline: "Un tunnel qui emmènera cette petite fille vers un monde mystérieux.",
        votes: 19336,
        trailer: ("Tny3gaN7CIA", "Bande Annonce VOSTFR", "fr"),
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
        cast: &[
            ("Leonardo DiCaprio", "Cobb", "/wo2hJpn04vbtmh0B9utCFdsQhxM.jpg"),
            ("Elliot Page", "Ariadne", "/nXO8DE4biVXY4UDYP0NdIY1zvXS.jpg"),
        ],
        poster: "/aej3LRUga5rhgkmRP6XMFw3ejbl.jpg",
        backdrop: "/8ZTVqvKDQ8emSGUEMjsS4yHAwrp.jpg",
        stills: &[
            "/ii8QGacT3MXESqBckQlyrATY0lT.jpg",
            "/s3TBrRGB1iav7gFOCNx3H31MoES.jpg",
            "/gqby0RhyehP3uRrzmdyUZ0CgPPe.jpg",
            "/28kKbSUvUz6P5RE1AuMJMO7IMfK.jpg",
        ],
        tagline: "Votre esprit abrite la scène du crime.",
        votes: 40892,
        trailer: ("9aijfXkbkXg", "Bande-annonce 3 VF", "fr"),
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
        cast: &[
            ("Song Kang-ho", "Kim Ki-taek", "/kBM9UTPYXUA2RNk210DXhztLFns.jpg"),
            ("Choi Woo-shik", "Kim Ki-woo", "/9mZ9DNopxpCLUjXd0rLd42TLamw.jpg"),
        ],
        poster: "/7hLSzZX2jROmEXz2aEoh6JKUFy2.jpg",
        backdrop: "/hiKmpZMGZsrkA3cdce8a7Dpos1j.jpg",
        stills: &[
            "/TU9NIjwzjoKPwQHoHshkFcQUCG.jpg",
            "/8eihUxjQsJ7WvGySkVMC0EwbPAD.jpg",
            "/vbC0rzdrb7Ohc2TkbEbxtOABECe.jpg",
            "/cM0pnzCF6T7u1AAEYgyCG6Sua6k.jpg",
        ],
        tagline: "Cherchez l'intrus.",
        votes: 21841,
        trailer: ("_YD8WKEZaPo", "PARASITE - Bande-annonce officielle - VF", "fr"),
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
            (
                "Kōichi Yamadera",
                "Spike Spiegel (voix)",
                "/biov5jENp2XYfehkcdnRvi796Wi.jpg",
            ),
            (
                "Megumi Hayashibara",
                "Faye Valentine (voix)",
                "/3Alm4pmBIxpeeh0Sdippxdbkpne.jpg",
            ),
        ],
        poster: "/hbLDwYri1pyiEIMpICgftu7s8NE.jpg",
        backdrop: "/A4PHx94G7mvM3b8vsDJ5HEaQ6uv.jpg",
        stills: &[
            "/n2EFmkreI79Ih5nNdeMMi13gsK1.jpg",
            "/giSQsxuWTDiYCIm63iQvfOc2bbP.jpg",
            "/f8ioO77KUZu4wYqc30UccaxrGk6.jpg",
            "/xDSm0Kx6snNa2L4sEpGOlnuMFxR.jpg",
        ],
        tagline: "",
        votes: 2087,
        trailer: ("QCaEJZqLeTU", "Official Trailer", "en"),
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
            (
                "Bryan Cranston",
                "Walter White",
                "/kNyTXGkiSP8W4Gs60hF7UoxZnWN.jpg",
            ),
            ("Aaron Paul", "Jesse Pinkman", "/8Ac9uuoYwZoYVAIJfRLzzLsGGJn.jpg"),
        ],
        poster: "/hVVxgGZFR3JaXmkstnG1IR9Qbt6.jpg",
        backdrop: "/tsRy63Mu5cu8etL1X7ZLyf7UP1M.jpg",
        stills: &[
            "/sp1RSDvoVsbvDouQx1A75ebU35e.jpg",
            "/84XPpjGvxNyExjSuLQe0SzioErt.jpg",
            "/wSztOsbdspDi0E6dWU1cxNmYDV9.jpg",
            "/gc8PfyTqzqltKPW3X0cIVUGmagz.jpg",
        ],
        tagline: "Souviens-toi de mon nom.",
        votes: 19232,
        trailer: (
            "CoWsuFdqeYE",
            "Breaking Bad - Serie Netflix - Bande Annonce VF - 2008",
            "fr",
        ),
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
            (
                "Emilia Clarke",
                "Daenerys Targaryen",
                "/iFY6t7Ux9r70WB7Sp0TTVz6eGtm.jpg",
            ),
            ("Kit Harington", "Jon Snow", "/iGXlJbExWwZmo9sUDsYuzf4Sv4y.jpg"),
        ],
        poster: "/eRMfekBOnwyE9G0ffyEJIBOjX2n.jpg",
        backdrop: "/zZqpAXxVSBtxV9qPBcscfXBcL2w.jpg",
        stills: &[
            "/wXSnajAZ5ppTKa8Z5zzWGOK85YH.jpg",
            "/4kTINu9mv2YV1PqFqPGG1FZMnhi.jpg",
            "/jJojoFmsuLPQz8AOdkeV0b686RN.jpg",
            "/suopoADq0k8YZr4dQXcU6pToj6s.jpg",
        ],
        tagline: "L'hiver arrive.",
        votes: 28271,
        trailer: (
            "aAF12LNAeNI",
            "Game of Thrones - Saison 1 - Bande-annonce [VOSTFR]",
            "fr",
        ),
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
            ("Junya Enoki", "Yuji Itadori (voix)", ""),
            ("Yuichi Nakamura", "Satoru Gojo (voix)", ""),
        ],
        poster: "/w2Shg7bI5WB7LINt1KxB7eihO8s.jpg",
        backdrop: "/gmECX1DvFgdUPjtio2zaL8BPYPu.jpg",
        stills: &[
            "/qpin8cASXEVtwhzNsprHYFiOAGk.jpg",
            "/9CsTtHlvErQ93jvIWIjs06G0Abe.jpg",
            "/3US5UXJSStOVozc6EwhGSMDguol.jpg",
            "/j2GvamiUMRpPjmNQSSht0Q7Z7e9.jpg",
        ],
        tagline: "Un garçon se bat… pour une « mort juste ».",
        votes: 4763,
        trailer: ("hkir9oZs0M0", "JUJUTSU KAISEN | TRAILER VF", "fr"),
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
        cast: &[
            ("Millie Bobby Brown", "Eleven", "/7dTkMQCAX8Fi4DuNTmyLrbZUUie.jpg"),
            ("David Harbour", "Jim Hopper", "/qMFtMWlYVtFVyBoBhX5IoA5sN5a.jpg"),
        ],
        poster: "/iGZkjG3BDTuWsWu9Cdmh2jh3q7d.jpg",
        backdrop: "/9P4IIMYY3HifqeruZq0ZZ9g7YUi.jpg",
        stills: &[
            "/8zbAoryWbtH0DKdev8abFAjdufy.jpg",
            "/56v2KjBlU4XaOv9rVYEQypROD7P.jpg",
            "/kiFJZHRyTV207BhLRtUu3sAsJKh.jpg",
            "/2MaumbgBlW1NoPo3ZJO38A6v7OS.jpg",
        ],
        tagline: "À chaque fin son commencement.",
        votes: 22228,
        trailer: ("DM6kl2ySJl0", "Bande Annonce 2 [VOSTFR]", "fr"),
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
            ("Justin Roiland", "Rick Sanchez (voix)", ""),
            (
                "Chris Parnell",
                "Jerry Smith (voix)",
                "/9Ga03Y9TVIqTZJ4I9rfL740ibgJ.jpg",
            ),
        ],
        poster: "/s11re4xQLZ6pRPv2sqXnK8CCvGn.jpg",
        backdrop: "/iFOkrSrJRwE27PwbyQeYLlMJXzw.jpg",
        stills: &[
            "/i4PpW1XyRlBuSNSIBRIIwSjEpjl.jpg",
            "/5BDNWWHweQL0q1fmTv7gmRXfnl4.jpg",
            "/uGy4DCmM33I7l86W7iCskNkvmLD.jpg",
            "/8aCek7W6BovH7M4enWjqrGptvQ8.jpg",
        ],
        tagline: "La science est logique, ce n'est pas le cas de la famille.",
        votes: 11646,
        trailer: ("WNhH00OIPP0", "Season 1 Promos", "en"),
    },
];

/// Titles still to come: only a discovery of what comes out soon lists them.
pub(super) const UPCOMING: &[FakeTitle] = &[FakeTitle {
    media_type: MediaType::Movie,
    tmdb_id: 990_001,
    tvdb_id: 0,
    title: "Le Dernier Hiver",
    original_title: "The Last Winter",
    original_language: "en",
    origin_country: "US",
    year: 2030,
    genre_ids: &[53, 18],
    runtime: 124,
    seasons: 0,
    episodes: 0,
    rating: 0.0,
    overview: "Un village isolé par la neige attend un printemps qui ne vient pas.",
    director: "Camille Martin",
    cast: &[],
    poster: "",
    backdrop: "",
    stills: &[],
    tagline: "",
    votes: 0,
    trailer: ("last-winter", "Bande-annonce", "fr"),
}];

pub(super) fn find(media_type: MediaType, tmdb_id: i32) -> Option<&'static FakeTitle> {
    CATALOGUE
        .iter()
        .chain(UPCOMING)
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

    /// A season still to come, that Sonarr knows already: Breaking Bad's sixth.
    pub fn next_season(&self) -> Option<i32> {
        (self.media_type == MediaType::Tv && self.tmdb_id == 1396).then_some(self.seasons + 1)
    }

    pub fn imdb_id(&self) -> String {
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
        result["poster_path"] = json!(self.poster);
        result["overview"] = json!(self.overview);
        if with_media_type {
            result["media_type"] = json!(self.media_type.as_str());
        }
        result
    }

    /// As the detail TMDB gives with `append_to_response=external_ids,credits,videos,images`.
    /// Themes of a few titles, as TMDB names them.
    pub fn keywords(&self) -> &'static [&'static str] {
        match (self.media_type, self.tmdb_id) {
            (MediaType::Movie, 27_205) => &["dream", "heist", "subconscious"],
            (MediaType::Tv, 1396) => &["drug dealer", "chemistry teacher"],
            _ => &[],
        }
    }

    /// What viewers wrote of a few titles; one review is empty, as some are on TMDB.
    pub fn reviews(&self) -> Value {
        let results = match (self.media_type, self.tmdb_id) {
            (MediaType::Movie, 27_205) => json!([
                { "author": "dreamer", "content": "A puzzle that rewards a second viewing.", "author_details": { "rating": 9.0 } },
                { "author": "silent", "content": "  ", "author_details": { "rating": null } },
                { "author": "skeptic", "content": "Clever, but cold.", "author_details": { "rating": null } },
            ]),
            _ => json!([]),
        };
        json!({ "id": self.tmdb_id, "page": 1, "results": results, "total_pages": 1 })
    }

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
            .map(|(order, (name, character, portrait))| {
                json!({
                    "name": name,
                    "character": character,
                    "order": order,
                    "profile_path": Some(portrait).filter(|path| !path.is_empty()),
                })
            })
            .collect();
        // The backdrop comes first among the pictures, as TMDB lists it.
        let backdrops: Vec<Value> = std::iter::once(&self.backdrop)
            .chain(self.stills)
            .map(|path| json!({ "file_path": path, "iso_639_1": null }))
            .collect();
        let (key, name, language) = self.trailer;
        // TMDB lists no creator for an anime: its direction is in the crew.
        let is_anime = self.origin_country == "JP";
        let (created_by, job) = match self.media_type {
            MediaType::Movie => (json!([]), "Director"),
            MediaType::Tv if is_anime => (json!([]), "Series Director"),
            MediaType::Tv => (json!([{ "name": self.director }]), "Executive Producer"),
        };
        let mut details = self.search_result(false);
        let keywords: Vec<Value> = self
            .keywords()
            .iter()
            .enumerate()
            .map(|(id, name)| json!({ "id": id + 1, "name": name }))
            .collect();
        // A film lists them under `keywords`, a series under `results`.
        details["keywords"] = match self.media_type {
            MediaType::Movie => json!({ "keywords": keywords }),
            MediaType::Tv => json!({ "results": keywords }),
        };
        details["genres"] = json!(genres);
        details["origin_country"] = json!([self.origin_country]);
        details["credits"] = json!({ "cast": cast, "crew": [{ "name": self.director, "job": job }] });
        details["created_by"] = created_by;
        details["backdrop_path"] = json!(self.backdrop);
        details["tagline"] = json!(self.tagline);
        details["vote_count"] = json!(self.votes);
        details["production_countries"] =
            json!([{ "iso_3166_1": self.origin_country, "name": self.origin_country }]);
        details["images"] = json!({ "backdrops": backdrops, "logos": [], "posters": [] });
        // A making-of comes before the trailer: Askarr must pick the trailer.
        details["videos"] = json!({ "results": [
            { "key": "making-of", "site": "YouTube", "type": "Featurette", "name": "Making of", "iso_639_1": "en", "official": true },
            { "key": key, "site": "YouTube", "type": "Trailer", "name": name, "iso_639_1": language, "official": true },
        ] });
        match self.media_type {
            MediaType::Movie => {
                // In French cinemas on 16 December of its year.
                details["release_dates"] = json!({ "results": [{
                    "iso_3166_1": "FR",
                    "release_dates": [{ "release_date": format!("{}-12-16T00:00:00.000Z", self.year), "type": 3, "note": "" }],
                }] });
                details["runtime"] = json!(self.runtime);
                details["imdb_id"] = json!(self.imdb_id());
                details["external_ids"] = json!({ "imdb_id": self.imdb_id() });
            }
            MediaType::Tv => {
                details["networks"] = json!([{ "name": "Netflix" }]);
                if let Some(season) = self.next_season() {
                    details["next_episode_to_air"] =
                        json!({ "air_date": "2030-01-09", "season_number": season, "episode_number": 1 });
                }
                details["seasons"] = (1..=self.seasons)
                    .map(|season| {
                        json!({
                            "season_number": season,
                            "episode_count": self.first_season_episodes(),
                            "air_date": format!("{}-01-01", self.year + season - 1),
                        })
                    })
                    .collect();
                details["number_of_seasons"] = json!(self.seasons);
                details["number_of_episodes"] = json!(self.episodes);
                details["external_ids"] = json!({ "imdb_id": self.imdb_id(), "tvdb_id": self.tvdb_id });
            }
        }
        details
    }

    /// One season as TMDB details it: every season has as many episodes as the first,
    /// one aired a day from the first of January.
    pub fn season(&self, season: i32) -> Option<Value> {
        if self.media_type != MediaType::Tv || !(1..=self.seasons).contains(&season) {
            return None;
        }
        let episodes: Vec<Value> = (1..=self.first_season_episodes())
            .map(|episode| {
                json!({
                    "episode_number": episode,
                    "name": format!("Chapitre {episode}"),
                    "overview": format!("Épisode {episode} de la saison {season} de {}.", self.title),
                    "air_date": format!("{}-01-{:02}", self.year + season - 1, episode.min(28)),
                    "runtime": 45,
                    "still_path": self.backdrop,
                })
            })
            .collect();
        Some(json!({ "season_number": season, "episodes": episodes }))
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
