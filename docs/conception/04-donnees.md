# Données

## 1. Support

La base se choisit à l'installation du serveur **[Décidé]** :

| Base | Quand | Réglage |
|---|---|---|
| **SQLite** (par défaut) | Cas normal : rien à installer | Fichier `/data/askarr.db`, mode WAL |
| **PostgreSQL** | On a déjà un serveur PostgreSQL et on veut tout y mettre | `ASKARR_DATABASE_URL=postgres://…` |
| **MySQL / MariaDB** | Idem avec MySQL | `ASKARR_DATABASE_URL=mysql://…` |

### Une seule couche d'accès

- Tout le serveur passe par **SeaORM** **[Proposé]**, qui sait parler aux trois bases.
  Aucune requête SQL n'est écrite à la main pour une base en particulier.
- Les **migrations** sont écrites une seule fois, dans le langage de migration de SeaORM,
  et appliquées au démarrage. Le serveur refuse de démarrer si une migration échoue.
- Le reste du serveur ne voit pas la base : il appelle des dépôts (`FicheRepository`,
  `ProposalRepository`, …) définis par des traits. Les tests unitaires leur substituent
  des versions en mémoire.

### Règles pour rester portable

Le schéma s'en tient à ce que les trois bases font de la même façon.

| Besoin | Choix |
|---|---|
| Identifiants | UUID v7 en texte de 36 caractères |
| Dates | Date et heure UTC sans fuseau (`DATETIME` en MySQL, `timestamp` en PostgreSQL, texte en SQLite) ; le serveur écrit toujours de l'UTC. Pas de `TIMESTAMP` MySQL, limité à 2038 |
| Listes et objets (genres, réglages) | JSON rangé dans une colonne de texte, lu et validé par le serveur |
| Valeurs à choix fermé (états, types) | Texte court ; la liste des valeurs permises est contrôlée par le serveur, pas par une contrainte de la base |
| Colonnes indexées ou uniques | Texte de longueur bornée (MySQL ne sait pas indexer un texte sans limite) |
| Données binaires (secrets chiffrés, vecteurs) | Colonne binaire ordinaire |
| Recherche de texte, fonctions propres à une base | Non utilisées |
| Encodage | UTF-8 complet (`utf8mb4` pour MySQL) |

Ce que ce choix coûte : tous les tests d'intégration tournent sur les trois bases, et
aucune facilité propre à une base n'est utilisable. MySQL est celle qui demande le plus
de précautions.

Il n'y a pas d'outil de bascule d'une base à l'autre dans la première version : on
choisit à l'installation. Un export et un import des données personnelles (fiches) en
JSON permettent de repartir sur une autre base **[Proposé]**.

Le schéma ci-dessous est le schéma logique, écrit en SQL de SQLite pour être lisible.
Les contraintes `CHECK` y montrent les valeurs permises ; dans le code, c'est le serveur
qui les contrôle.

## 2. Schéma

### Accès

Askarr ne garde aucun mot de passe. Un téléphone est autorisé parce qu'il a été appairé
par code (il est alors au propriétaire) ou parce que la personne s'est connectée avec son
compte Jellyfin (il est alors à son profil).

```sql
CREATE TABLE server_identity (
  id         INTEGER PRIMARY KEY CHECK (id = 1),      -- une seule ligne
  server_id  TEXT NOT NULL,                           -- UUID créé au premier démarrage
  created_at TEXT NOT NULL
);

CREATE TABLE pairing_codes (
  id              TEXT PRIMARY KEY,
  code_hash       TEXT NOT NULL UNIQUE,               -- SHA-256 du code ; le code n'est jamais stocké
  created_by      TEXT NOT NULL,                      -- 'startup', 'cli' ou identifiant de l'appareil qui l'a demandé
  failed_attempts INTEGER NOT NULL DEFAULT 0,
  expires_at      TEXT NOT NULL,                      -- 10 minutes après la création
  used_at         TEXT,
  created_at      TEXT NOT NULL
);

CREATE TABLE profiles (
  id                 TEXT PRIMARY KEY,                -- celui du propriétaire est fixe
  name               TEXT NOT NULL,                   -- nom du compte Jellyfin ; vide : propriétaire sans compte relié
                                                      -- (au démarrage, un nom vide reprend celui du compte déjà relié)
  role               TEXT NOT NULL CHECK (role IN ('owner','member')),
  jellyfin_user_id   TEXT UNIQUE,                     -- compte Jellyfin d'un membre
  jellyfin_synced_at TEXT,                            -- dernier import de l'historique d'un membre
  removed_at         TEXT,                            -- retiré par le propriétaire
  created_at         TEXT NOT NULL,
  owners_own         INTEGER NOT NULL DEFAULT 0       -- déclaré par le propriétaire comme un autre profil à lui
);

-- Ce qu'un profil dit de ses propres goûts.
CREATE TABLE profile_preferences (
  profile_id       TEXT PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE,
  about            TEXT NOT NULL,                     -- quelques mots, 600 caractères au plus
  liked_genres     TEXT NOT NULL,                     -- liste JSON de clés de genre
  avoided_genres   TEXT NOT NULL,
  watches          TEXT NOT NULL,                     -- liste JSON : 'film' | 'series' | 'anime' ; vide : tout
  audience         TEXT NOT NULL,                     -- 'all' | 'from10' | 'from12' | 'from16' | 'adults'
  max_film_minutes INTEGER,
  films_from_year  INTEGER,
  updated_at       TEXT NOT NULL
);

CREATE TABLE devices (
  id           TEXT PRIMARY KEY,
  profile_id   TEXT NOT NULL,                         -- le profil auquel il appartient
  token_hash   TEXT NOT NULL UNIQUE,                  -- SHA-256 du jeton ; le jeton n'est jamais stocké
  name         TEXT NOT NULL,                         -- ex. « iPhone de … », modifiable
  platform     TEXT NOT NULL CHECK (platform IN ('ios','android')),
  app_version  TEXT NOT NULL,
  created_at   TEXT NOT NULL,
  last_seen_at TEXT NOT NULL,
  revoked_at   TEXT
);
```

Le profil du propriétaire existe toujours, sous un identifiant fixe : tout ce qui existait
avant les profils lui appartient. Les tables `fiches`, `conversations`, `proposals` et
`additions` portent elles aussi un `profile_id` ; aucune requête de l'API ne les lit sans
lui. Le compte Jellyfin du propriétaire reste dans le réglage `jellyfin` ; celui d'un
membre est dans son profil.

### Réglages

```sql
CREATE TABLE settings (
  key        TEXT PRIMARY KEY,        -- ex. 'radarr', 'sonarr', 'general', 'provider.claude'
  value      TEXT NOT NULL,           -- JSON validé par le serveur ; aucun secret
  updated_at TEXT NOT NULL
);

CREATE TABLE secrets (
  key        TEXT PRIMARY KEY,        -- ex. 'radarr.api_key', 'jellyfin.access_token'
  nonce      BLOB NOT NULL,
  ciphertext BLOB NOT NULL,           -- AES-256-GCM, clé maîtresse hors de la base
  updated_at TEXT NOT NULL
);
```

Contenu des réglages (JSON) :

| Clé | Champs |
|---|---|
| `general` | `language`, `dailyMessageLimit`, `conversationRetentionDays`, `proposalTtlDays` |
| `tmdb` | `language`, `region` |
| `radarr` | `url`, `qualityProfileId`, `rootFolderPath`, `minFreeSpaceGb`, `maxMovieSizeGb?` |
| `sonarr` | `url`, `qualityProfileId`, `rootFolderPath`, `animeQualityProfileId?`, `animeRootFolderPath?`, `minFreeSpaceGb`, `maxSizePerHourGb?` |
| `jellyfin` | `url`, `userId`, `userName`, `syncIntervalHours`, `lastSyncAt` |
| `prowlarr` | `url` (facultatif) |
| `qbittorrent` | `url`, `username` (facultatif) |
| `provider.claude`, `provider.openai` | `mode` (`subscription`, `api_key`), `defaultModel`, `effort` |
| `provider.openrouter` | `models` (ceux que le propriétaire a retenus, 20 au plus), `defaultModel` (l'un d'eux) |
| `agent` | `defaultProvider` |

Secrets : `tmdb.api_key`, `radarr.api_key`, `sonarr.api_key`, `jellyfin.access_token`,
`prowlarr.api_key`, `qbittorrent.password`, `provider.claude.api_key`, `provider.openai.api_key`,
`provider.openrouter.api_key`, et pour chaque membre `jellyfin.access_token.<profil>` : le
jeton de sa session Jellyfin, qui sert à lire son historique.

Les options d'installation ne sont pas dans la base : l'activation du RAG, son
fournisseur, son modèle et sa clé viennent des variables d'environnement du serveur
(voir [08-exploitation.md](08-exploitation.md)).

### Titres

Copie locale des titres cités par une fiche ou une proposition. Ce n'est pas un
catalogue : seuls les titres utiles y entrent.

```sql
CREATE TABLE titles (
  id             TEXT PRIMARY KEY,
  media_type     TEXT NOT NULL CHECK (media_type IN ('movie','tv')),
  tmdb_id        INTEGER NOT NULL,
  tvdb_id        INTEGER,                 -- séries : nécessaire à Sonarr
  imdb_id        TEXT,
  title          TEXT NOT NULL,           -- dans la langue réglée
  original_title TEXT,
  year           INTEGER,
  is_anime       INTEGER NOT NULL DEFAULT 0,
  genres         TEXT NOT NULL DEFAULT '[]',   -- JSON
  runtime_minutes INTEGER,                -- films
  seasons        INTEGER,                 -- séries
  episodes       INTEGER,                 -- séries
  tmdb_rating    REAL,
  poster_path    TEXT,
  overview       TEXT,
  fetched_at     TEXT NOT NULL,
  UNIQUE (media_type, tmdb_id)
);

CREATE TABLE tmdb_cache (
  key        TEXT PRIMARY KEY,            -- chemin + paramètres normalisés
  body       TEXT NOT NULL,               -- JSON
  expires_at TEXT NOT NULL
);
```

### Fiches

```sql
CREATE TABLE fiches (
  id               TEXT PRIMARY KEY,
  profile_id       TEXT NOT NULL,         -- une fiche par titre et par profil
  title_id         TEXT NOT NULL REFERENCES titles(id),
  rating           INTEGER CHECK (rating BETWEEN 1 AND 10),  -- note entière sur 10 ; NULL = pas encore noté
  review           TEXT,
  watch_status     TEXT NOT NULL CHECK (watch_status IN ('watched','in_progress')),
  watched_at       TEXT,                  -- dernière lecture complète
  episodes_watched INTEGER,               -- séries
  source           TEXT NOT NULL CHECK (source IN ('jellyfin','manual')),
  jellyfin_item_id TEXT,
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL
);
```

Règles :

- la note est un entier de 1 à 10 (révisé le 2026-12-03 : elle allait par demi-points,
  stockée doublée ; une migration a arrondi les demi-points au point supérieur) ;
- l'import Jellyfin ne touche jamais à `rating` ni à `review` ;
- une fiche saisie à la main et retrouvée ensuite dans Jellyfin garde `source = 'manual'`
  et reçoit `jellyfin_item_id`.

**La bibliothèque n'est pas stockée.** La liste des titres possédés est lue dans Radarr
et Sonarr, par le même instantané d'une minute que l'état d'un titre, puis croisée avec
`fiches` :

- un titre possédé et jamais vu n'a pas de fiche ; elle se crée à la première note, au
  premier avis ou à l'import Jellyfin ;
- une fiche dont le titre n'est pas dans la bibliothèque (vu au cinéma, fichier supprimé
  depuis) est un titre « vu ailleurs ». Elle n'est jamais supprimée d'office : retirer un
  titre de Radarr ou de Sonarr ne touche ni à la note ni à l'avis ;
- le titre, l'année et l'affiche affichés dans la liste viennent de Radarr et de Sonarr,
  sans appel à TMDB pour chaque titre. **[À vérifier]** à l'étape 4 : l'adresse de
  l'affiche dans leurs réponses.

### Recherche dans les avis (si RAG)

```sql
CREATE TABLE review_embeddings (
  fiche_id     TEXT PRIMARY KEY REFERENCES fiches(id) ON DELETE CASCADE,
  provider     TEXT NOT NULL,             -- 'voyage' | 'mistral'
  model        TEXT NOT NULL,
  dimensions   INTEGER NOT NULL,
  vector       BLOB NOT NULL,             -- Float32, petit-boutiste
  content_hash TEXT NOT NULL,             -- SHA-256 du texte indexé
  created_at   TEXT NOT NULL
);
```

**Où sont les vecteurs.** Ils sont enregistrés **dans la base**, sur disque, dans cette
table : ils survivent à un redémarrage et ne sont pas recalculés à chaque lancement. La
mémoire vive ne sert qu'à la comparaison :

- au démarrage, puis à chaque avis ajouté ou modifié, le serveur charge les vecteurs en
  mémoire ;
- une recherche compare le vecteur de la requête à ceux-là, sans relire la base ;
- un vecteur pèse environ 4 Ko (1024 nombres) : 1 000 avis occupent 4 Mo de mémoire,
  10 000 avis 40 Mo.

Ce choix fonctionne à l'identique sur SQLite, PostgreSQL et MySQL, sans extension comme
pgvector. Il conviendrait mal à des centaines de milliers d'avis, ce qui n'est pas
l'usage d'Askarr.

### Discussions

```sql
CREATE TABLE conversations (
  id                 TEXT PRIMARY KEY,
  title              TEXT NOT NULL,           -- début du premier message
  provider           TEXT NOT NULL,           -- 'claude' | 'openai'
  model              TEXT NOT NULL,
  backend_session_id TEXT,                    -- session du programme d'agent
  kind               TEXT NOT NULL DEFAULT 'discussion', -- 'discussion' | 'review' (entretien d'avis)
  title_id           TEXT,                    -- entretien d'avis : le titre dont on parle
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL            -- sert à la purge
);

CREATE TABLE messages (
  id              TEXT PRIMARY KEY,
  conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  role            TEXT NOT NULL CHECK (role IN ('user','assistant')),
  text            TEXT NOT NULL DEFAULT '',
  status          TEXT NOT NULL CHECK (status IN ('streaming','complete','cancelled','error')),
  error_code      TEXT,
  input_tokens    INTEGER,
  output_tokens   INTEGER,
  duration_ms     INTEGER,
  review_draft    INTEGER NOT NULL DEFAULT 0, -- entretien d'avis : cette réponse est l'avis rédigé
  created_at      TEXT NOT NULL,
  author_profile_id TEXT                      -- qui a écrit un message de personne ; vide : celui qui a ouvert la discussion
);

-- Les profils invités dans une discussion par la personne qui l'a ouverte.
CREATE TABLE conversation_participants (
  conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  profile_id      TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  created_at      TEXT NOT NULL,
  PRIMARY KEY (conversation_id, profile_id)
);

CREATE TABLE tool_calls (
  id          TEXT PRIMARY KEY,
  message_id  TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  name        TEXT NOT NULL,
  input       TEXT NOT NULL,                  -- JSON
  ok          INTEGER NOT NULL,
  summary     TEXT,                           -- ex. « 14 titres »
  duration_ms INTEGER,
  created_at  TEXT NOT NULL
);

CREATE TABLE seen_titles (                    -- titres renvoyés par un outil dans la discussion
  conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  media_type      TEXT NOT NULL,              -- 'movie' | 'tv'
  tmdb_id         INTEGER NOT NULL,
  first_seen_at   TEXT NOT NULL,
  PRIMARY KEY (conversation_id, media_type, tmdb_id)
);
```

### Propositions et ajouts

```sql
CREATE TABLE proposals (
  id              TEXT PRIMARY KEY,
  conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL,
  message_id      TEXT REFERENCES messages(id) ON DELETE SET NULL,
  title_id        TEXT NOT NULL REFERENCES titles(id),
  rank            INTEGER NOT NULL CHECK (rank BETWEEN 1 AND 5),
  reason          TEXT NOT NULL,
  library_status  TEXT NOT NULL,              -- état relu au moment de la proposition
  status          TEXT NOT NULL CHECK (status IN
                    ('proposed','adding','added','failed','dismissed','expired','superseded')),
  expires_at      TEXT NOT NULL,
  created_at      TEXT NOT NULL
);

CREATE TABLE additions (                      -- journal de tout ce qu'Askarr a ajouté
  id          TEXT PRIMARY KEY,
  title_id    TEXT NOT NULL REFERENCES titles(id),
  proposal_id TEXT REFERENCES proposals(id) ON DELETE SET NULL,   -- NULL = ajout à la main
  service     TEXT NOT NULL CHECK (service IN ('radarr','sonarr')),
  service_id  INTEGER,                        -- identifiant dans Radarr ou Sonarr
  outcome     TEXT NOT NULL CHECK (outcome IN ('added','failed')),
  error_code  TEXT,
  created_at  TEXT NOT NULL
);
```

Le journal `additions` survit à la purge des discussions : on peut toujours savoir ce
qu'Askarr a ajouté, et quand.

### Consommation

```sql
CREATE TABLE usage_daily (
  day           TEXT NOT NULL,                -- 'AAAA-MM-JJ', fuseau du serveur
  provider      TEXT NOT NULL,
  messages      INTEGER NOT NULL DEFAULT 0,
  input_tokens  INTEGER NOT NULL DEFAULT 0,
  output_tokens INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (day, provider)
);
```

## 3. États d'une proposition

```
proposed ──confirmation──► adding ──succès──► added
    │                         └────échec───► failed ──nouvel essai──► adding
    ├──refus de l'utilisateur──► dismissed
    ├──délai dépassé──────────► expired
    └──nouvelle série dans le même tour──► superseded
```

Le passage `proposed → adding` se fait par une mise à jour conditionnelle
(`UPDATE … WHERE status IN ('proposed','failed')`). Un double appui ne peut donc pas
lancer deux ajouts.

## 4. Secrets

- Clé maîtresse de 32 octets, créée au premier démarrage dans `/data/secret.key`
  (droits `0600`). Elle peut aussi être fournie par la variable `ASKARR_SECRET_KEY`.
  Elle reste hors de la base, quelle que soit la base choisie.
- Chaque secret est chiffré en AES-256-GCM avec un nonce aléatoire ; le nom du secret
  sert de donnée associée, pour qu'un chiffré ne puisse pas être recopié sous un autre nom.
- L'API ne renvoie jamais un secret. Elle indique seulement s'il est défini.
- Les journaux ne contiennent ni secret, ni jeton, ni texte d'avis.
- Le mot de passe Jellyfin n'est pas conservé : seul le jeton d'accès rendu par Jellyfin
  l'est.
- Les connexions par abonnement ne sont pas dans la base : elles sont dans les dossiers
  des programmes d'agent, qu'Askarr ne lit pas.

## 5. Conservation

| Donnée | Durée | Mécanisme |
|---|---|---|
| Discussions, messages, appels d'outils | Sans limite par défaut ; délai sans activité réglable, 0 = jamais | Tâche quotidienne |
| Sessions du programme d'agent | Supprimées avec leur discussion | Même tâche |
| Propositions non confirmées | 7 jours, puis `expired` | Tâche quotidienne |
| Journal des ajouts | Sans limite | — |
| Fiches | Sans limite ; supprimables une à une | — |
| Cache TMDB | 24 h pour un détail, 1 h pour une recherche | À la lecture, plus purge quotidienne |
| Codes d'appairage | 10 minutes, usage unique | À la lecture, plus purge quotidienne |
| Appareils appairés | Jusqu'à leur retrait ; retirés d'office après 180 jours sans activité **[Proposé]** | Tâche quotidienne |

Suppression par l'utilisateur : une discussion, une fiche, ou toutes les données
personnelles (fiches, discussions, vecteurs) depuis les réglages.

### Sur le téléphone

| Donnée | Emplacement |
|---|---|
| Jeton d'appareil | Coffre du système (`expo-secure-store`) |
| Adresse et identifiant du serveur, langue | Préférences de l'application |
| Fiches, discussions, résultats | En mémoire seulement, rechargés depuis le serveur |

Retirer l'appareil ou désinstaller l'application ne laisse rien d'utilisable.

## 6. Ce qui part chez des tiers

| Destinataire | Ce qui est envoyé |
|---|---|
| Fournisseur de modèle | Les messages, les résultats d'outils : titres, notes, extraits ou texte d'avis, historique de visionnage |
| TMDB | Les termes de recherche. L'application charge les affiches directement chez TMDB |
| Voyage AI ou Mistral (si RAG) | Le texte des avis et les requêtes de recherche dans les avis |
| Radarr, Sonarr, Jellyfin | Rien qui sorte du réseau du propriétaire |

Ce tableau est repris dans les réglages de l'application et dans le README.
