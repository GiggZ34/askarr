# API

API entre l'application mobile et le serveur. Préfixe : `/api/v1`. Corps en JSON.

Le serveur (Rust) est la référence : il produit la description OpenAPI de ses routes et
de ses événements à partir de ses propres types. Les types TypeScript de l'application
sont générés depuis cette description ; l'intégration continue échoue s'ils ne sont plus
à jour.

## 1. Règles communes

### Authentification

- Chaque téléphone détient un **jeton d'appareil** opaque (32 octets aléatoires),
  envoyé par `Authorization: Bearer <jeton>`.
- Pas de cookie. Askarr ne garde aucun mot de passe.
- Un jeton appartient à un **profil**. Celui du propriétaire tient le compte ; celui
  d'un membre n'atteint que ses propres fiches, discussions et propositions : celles d'un
  autre profil rendent `404`.
- Les routes du compte (réglages, connexions, connexion aux fournisseurs, codes
  d'appairage, profils) rendent `403 owner_only` à un membre.
- Sans jeton valide, ou avec le jeton d'un appareil ou d'un profil retiré : `401`.
  L'application revient alors à l'écran de connexion.
- Chaque requête porte `X-Askarr-App-Version`. Si la version est trop ancienne pour le
  serveur : `426 app_too_old`.

### Erreurs

```json
{ "error": { "code": "radarr_unreachable", "message": "Radarr did not respond.", "details": {} } }
```

`code` est stable et sert de clé de traduction côté client ; `message` est un texte en
anglais destiné aux journaux et au débogage.

| Statut | Usage |
|---|---|
| `400` | Corps invalide (`validation_failed`, avec le détail par champ) ; code d'appairage refusé (`pairing_code_invalid`) |
| `401` | Jeton d'appareil absent, inconnu ou retiré |
| `426` | Application trop ancienne pour ce serveur |
| `404` | Ressource inconnue |
| `409` | État incompatible (`already_in_library`, `proposal_expired`, `turn_in_progress`) |
| `422` | Règle refusée (`not_enough_disk_space`, `setting_missing`) |
| `429` | Limite atteinte (`daily_limit_reached`, `too_many_attempts`) |
| `502` | Un service externe a échoué (`radarr_unreachable`, `tmdb_unauthorized`, …) |

## 2. Appairage et appareils

| Méthode et chemin | Rôle |
|---|---|
| `GET /server` | Sans authentification. Rend `serverId`, `version`, `minAppVersion`. Sert à vérifier que l'adresse saisie est bien un serveur Askarr |
| `POST /pairing` | Sans authentification. Corps : `code`, `deviceName`, `platform`, `appVersion`. Rend le jeton d'appareil, une seule fois |
| `POST /session/jellyfin` | Sans authentification. Corps : `username`, `password`, `deviceName`, `platform`, `appVersion`. Vérifie le nom et le mot de passe auprès du Jellyfin de l'installation, crée le profil à la première connexion et rend le jeton d'appareil. `403 owner_uses_pairing_code` pour le compte Jellyfin du propriétaire, `403 profile_removed`, `422 setting_missing` si Jellyfin n'est pas relié, `502 jellyfin_unauthorized` si Jellyfin refuse. Compte dans la même limite d'essais que l'appairage |
| `GET /me` | Le profil et l'appareil de la requête |
| `GET /me/preferences` | Ce que le profil a dit de ses goûts : `about`, `likedGenres`, `avoidedGenres`, `watches`, `audience`, `maxFilmMinutes`, `filmsFromYear`. Les valeurs par défaut ne disent rien |
| `PUT /me/preferences` | Les remplace. Tous les champs sont facultatifs. `400` : plus de 600 caractères, un genre à la fois aimé et évité, un nombre hors bornes |
| `GET /me/streaming` | Les abonnements du profil : `country` (le sien, ou celui du serveur), `countryChosen`, `onlyMine`, `subscriptions` (`providerId`, `country`, `name`, `logoUrl`) |
| `PUT /me/streaming` | Les remplace : `country` (facultatif), `onlyMine`, `subscriptions` (`providerId`, `country`). `400` : un code pays qui n'est pas deux majuscules, plus de 60 abonnements |
| `GET /me/watchlist` | Les titres gardés à regarder, le dernier d'abord : le titre, `addedAt`, `onSubscriptions` (`providerId`, `country`, `name`) |
| `PUT /me/watchlist/{mediaType}/{tmdbId}` | Garde un titre à regarder ; le garder de nouveau ne change rien. `409 watchlist_full` : 500 titres déjà |
| `DELETE /me/watchlist/{mediaType}/{tmdbId}` | Le retire ; retirer un titre absent ne change rien |
| `GET /streaming/countries` | Les pays dont TMDB connaît les plateformes : `code`, `name` |
| `GET /streaming/platforms?country=US` | Les plateformes d'un pays, les plus regardées d'abord : `id`, `name`, `logoUrl` |
| `GET /people` | Les autres personnes du foyer (`id`, `name`), le propriétaire d'abord : celles qu'on peut mentionner dans une discussion. Pour tous les profils |
| `POST /pairing/codes` | Propriétaire. Crée un code pour appairer un autre de ses appareils. Rend `code`, `expiresAt` et le contenu du code QR |
| `GET /devices` | Appareils, avec leur dernière activité et leur profil : tous pour le propriétaire, les siens pour un membre |
| `PATCH /devices/{id}` | Renomme un appareil (un membre : un des siens) |
| `DELETE /devices/{id}` | Retire un appareil ; son jeton cesse de fonctionner aussitôt (un membre : un des siens) |
| `GET /profiles` | Propriétaire. Les profils, le sien d'abord, avec le nombre d'appareils de chacun ; les profils retirés y figurent |
| `PATCH /profiles/{id}` | Propriétaire. Corps : `ownersOwn`. Déclare un membre comme un autre profil du propriétaire, ou revient dessus : ce profil utilise alors les fournisseurs en abonnement. `400` pour le profil du propriétaire |
| `DELETE /profiles/{id}` | Propriétaire. Retire un membre : ses appareils cessent de fonctionner, son compte Jellyfin ne peut plus se connecter, ses fiches sont gardées |
| `POST /profiles/{id}/restore` | Propriétaire. Rétablit un membre retiré |
| `GET /health` | État du serveur. Sans authentification, sans détail sensible |

### Déroulé de l'appairage

1. Le serveur crée un code : au premier démarrage (affiché dans ses journaux), par la
   commande `askarr pair`, ou à la demande d'un appareil déjà appairé.
2. Le code fait 8 caractères, sans lettres ni chiffres ambigus, par exemple `K7M2-9QXD`.
   Il vaut 10 minutes et ne sert qu'une fois.
3. L'application saisit l'adresse du serveur et appelle `GET /server`.
4. Elle envoie le code à `POST /pairing` et reçoit son jeton, qu'elle range dans le
   coffre du système avec `serverId`.
5. Le code est consommé. Après 5 essais faux, il est annulé ; les essais sont aussi
   limités par adresse (5 par minute, puis `429 too_many_attempts`). Un code faux,
   expiré, déjà utilisé ou annulé rend la même réponse, `400 pairing_code_invalid`, pour
   ne rien apprendre à qui essaie. Un essai faux compte contre tous les codes en cours.

Le serveur de développement (`askarr serve --dev`) accepte en plus le code fixe
`ASKR-DEV2`, sans limite d'usage.

Réponse de `POST /pairing` :

```json
{
  "device": { "id": "…", "name": "iPhone", "platform": "ios" },
  "token": "…",
  "server": { "serverId": "…", "version": "1.0.0" }
}
```

**Code QR** : il contient `askarr://pair?url=<adresse>&code=<code>`. Un appareil déjà
appairé l'affiche avec l'adresse qu'il utilise lui-même. La commande `askarr pair`
l'affiche dans le terminal quand la variable `ASKARR_PUBLIC_URL` est définie ; sinon elle
n'affiche que le code, et l'adresse se saisit à la main.

**Changement de serveur** : si `serverId` ne correspond plus à celui que le téléphone a
enregistré, l'application le signale et demande un nouvel appairage au lieu d'envoyer
son jeton.

## 3. Paramètres et connexions

| Méthode et chemin | Rôle |
|---|---|
| `GET /settings` | Tous les réglages, sans secret ; pour chaque secret, `{ "isSet": true }` |
| `PATCH /settings/{section}` | Modifie une section (`general`, `tmdb`, `radarr`, `sonarr`, `jellyfin`, `prowlarr`, `qbittorrent`, `dispatcharr`, `agent`, `claude`, `openai`, `openrouter`) par fusion (JSON Merge Patch) : seuls les champs envoyés changent, `null` remet la valeur par défaut. Le champ `apiKey` porte la clé de `tmdb`, `radarr` et `sonarr` : une chaîne est chiffrée, `null` l'efface. Pour `jellyfin`, seul `syncIntervalHours` se modifie ici. Une clé appartient à une adresse : changer l'adresse sans envoyer de clé efface la clé enregistrée. `maxMovieSizeGb` (`radarr`) et `maxSizePerHourGb` (`sonarr`) sont écrits dans le service lui-même ([06-connecteurs.md](06-connecteurs.md), section 5) : s'il ne les prend pas, la réponse est son erreur (`502`, ou `422` sans adresse ni clé), les autres champs restent enregistrés et la limite revient à sa valeur d'avant. Rend tous les réglages |
| `POST /connections/{service}/test` | `service` : `tmdb`, `radarr`, `sonarr`, `jellyfin`, `prowlarr`, `qbittorrent`, `dispatcharr`. Corps facultatif `url`, `apiKey` (pour qBittorrent : `username`, et son mot de passe dans `apiKey`) : teste ces valeurs sans les enregistrer, ou à défaut celles enregistrées. La clé enregistrée n'est jamais envoyée à une adresse fournie dans la requête : pour tester une autre adresse, il faut envoyer sa clé. Rend toujours `200` avec `ok`, la version du service, un message et, en cas d'échec, un code d'erreur (`radarr_unauthorized`, `sonarr_wrong_service`, `setting_missing`…) |
| `GET /server/status` | État du serveur et options disponibles (voir ci-dessous) |
| `GET /connections/{radarr\|sonarr}/options` | Profils de qualité et dossiers racine avec leur espace libre, lus en direct |
| `POST /connections/jellyfin/connect` | Corps : `url`, `username`, `password`. Authentifie auprès de Jellyfin, garde le jeton, oublie le mot de passe |
| `DELETE /connections/jellyfin` | Ferme la session Jellyfin et efface le jeton |
| `GET /providers/{claude\|openai\|openrouter}/models` | Modèles proposés par le fournisseur : `items` de `{ id, name, description, isDefault }`. Ceux d'OpenAI viennent de son programme ; ceux de Claude sont une liste fixe ; ceux d'OpenRouter sont ceux que le propriétaire a retenus, avec `inputPricePerMillion` et `outputPricePerMillion` (dollars par million de jetons) |
| `GET /providers/openrouter/catalogue` | Tous les modèles d'OpenRouter qui savent utiliser des outils, les plus utilisés d'abord, avec leurs prix. Pour les autres fournisseurs : la même liste que `models` |
| `POST /providers/{openai\|openrouter}/login` | Lance la connexion : rend `{ status: "pending", verificationUrl, userCode, expiresAt }`. Pour OpenAI, `userCode` est à saisir sur la page ; pour OpenRouter il est `null` : c'est la page qui montre un code. Remplace une connexion en attente. Pour Claude : `422 login_not_supported` |
| `POST /providers/openrouter/login/code` | Termine la connexion avec `{ code }`, le code montré par la page. `204` ; `409 login_not_waiting` sans connexion en attente ; `422 login_code_refused` si OpenRouter le refuse (la connexion reste ouverte) |
| `GET /providers/{id}/login` | Où en est la connexion : `none` (aucune en attente, ou réussie), `pending`, `failed` avec `error` |
| `DELETE /providers/{id}/login` | Abandonne la connexion en attente |
| `POST /providers/{openai\|openrouter}/logout` | Déconnecte l'abonnement sur le serveur. Pour OpenRouter : oublie la clé, qui reste valable chez OpenRouter tant qu'elle n'y est pas supprimée |

L'état des fournisseurs (installé, version, mode, connecté, modèle par défaut) est dans
`GET /server/status` ; leur mode, leur clé d'API et leur modèle se règlent par
`PATCH /settings/claude` et `PATCH /settings/openai`.
| `GET /usage?from=&to=` | Consommation par jour |
| `DELETE /data/personal` | Efface fiches, discussions et vecteurs. Corps : `confirm: "DELETE"` ; l'application demande une confirmation explicite avant |

### État du serveur

`GET /server/status` alimente l'écran « Serveur » de l'application. Il ne rend aucun
secret.

```json
{
  "server": { "version": "1.0.0", "startedAt": "2026-12-02T18:00:00Z", "minAppVersion": "1.0.0", "database": "sqlite", "agentIsolated": true },
  "services": {
    "tmdb":     { "configured": true, "reachable": true, "checkedAt": "…" },
    "radarr":   { "configured": true, "reachable": true, "version": "7.0.3", "freeSpaceGb": 494, "checkedAt": "…" },
    "sonarr":   { "configured": true, "reachable": false, "error": "sonarr_unreachable", "checkedAt": "…" },
    "jellyfin": { "configured": true, "reachable": true, "version": "12.4.0", "lastSyncAt": "…" }
  },
  "providers": {
    "claude": { "installed": true, "connected": true, "mode": "subscription", "defaultModel": "claude-opus-5-5" },
    "openai": { "installed": true, "connected": false, "mode": null, "defaultModel": null }
  },
  "options": [
    {
      "id": "rag",
      "enabled": true,
      "definedBy": "server",
      "details": { "provider": "voyage", "model": "…", "indexedReviews": 132, "pendingReviews": 0 },
      "error": null
    }
  ],
  "limits": { "dailyMessageLimit": 50, "messagesToday": 7 }
}
```

- L'état des services est vérifié au plus une fois par minute ; l'application peut
  forcer une vérification avec `?refresh=true`.
- `options` est une liste : l'application affiche toute option déclarée, avec un libellé
  générique si elle ne la connaît pas encore.
- `definedBy: "server"` signifie que l'option ne se change pas depuis l'application.
- Une option désactivée est rendue avec `enabled: false`, pour que l'application puisse
  dire qu'elle existe et comment l'activer.

## 4. Titres et bibliothèque

| Méthode et chemin | Rôle |
|---|---|
| `GET /titles/search?q=&type=&page=` | Recherche TMDB à la main. Chaque résultat porte son état en bibliothèque et sa fiche éventuelle |
| `GET /titles/shelves/{trending\|popular\|upcoming}?type=&page=` | Listes toutes faites de l'onglet Recherche, dans la même forme que la recherche : `trending` (la semaine ; films et séries mêlés sans `type`), `popular` (`type` obligatoire), `upcoming` (films qui sortent bientôt dans le pays des réglages TMDB ; pas de séries) |
| `GET /titles/{mediaType}/{tmdbId}` | Détail d'un titre, état, fiche, et `indexers` : les indexeurs d'où vient ce que le titre a ou télécharge, le dernier d'abord (un seul pour un film, chacun une fois pour une série ; vide si rien n'est connu) |
| `GET /titles/tv/{tmdbId}/seasons/{season}` | Les épisodes d'une saison : `title`, `number`, `monitored` (la saison entière est demandée), `libraryKnown` (faux quand Sonarr n'a pas pu être lu : les états ne sont alors pas connus) et `episodes` (`number`, `name`, `overview`, `airDate`, `runtimeMinutes`, `stillUrl`, `status` parmi `available`, `downloading`, `requested`, `absent`, `upcoming`, et `percent` pendant un téléchargement). Le détail d'une série donne `seasonList` (`number`, `episodes`, `available`) |
| `POST /library/episodes` | Demande à Sonarr un épisode (`tmdbId`, `season`, `episode`) ou une saison entière (sans `episode`), et lance la recherche. Une série que Sonarr n'a pas lui est donnée sans rien suivre d'autre, et reprise si la demande échoue ensuite. Écrit au journal, espace libre vérifié. `409 already_in_library`, `season_not_known`, `episode_not_known`, `episode_numbered_otherwise` (l'épisode de ce numéro n'a pas été diffusé le même jour dans Sonarr, qui numérote comme TVDB), `series_not_monitored`. La confirmation d'une proposition qui nomme un épisode demande cet épisode |
| `POST /library/seasons` | Précommande une saison à venir d'une série que Sonarr a : `tmdbId`, `season`. `409 season_not_known` : Sonarr n'a pas la série ou ne connaît pas encore la saison. Le détail d'un titre donne `nextSeason` (`number`, `monitored`) |
| `GET /titles/{mediaType}/{tmdbId}/watch` | Où le profil peut regarder un titre : `country`, `link` (page de TMDB), `offers` (`providerId`, `name`, `logoUrl`, `kind` : `subscription`, `free`, `ads`, `rent`, `buy`, `country`, `mine`). Ses abonnements d'abord, ceux des autres pays compris. Gardé douze heures. `vod` quand Dispatcharr offre le titre en vidéo à la demande, avec `watchUrl` : sa page dans Jellyfin, ou `null` ([06-connecteurs.md](06-connecteurs.md), section 6 quater) |
| `GET /titles/{mediaType}/{tmdbId}/sources` | Ce que les indexeurs ont pour un titre, lu par Prowlarr : `status` (`not_configured`, `not_released`, `checked`), `found`, `underLimit` et `limitGb` (films, si une taille maximale est réglée), `bestSeeders`. Une estimation, gardée une demi-heure. Pour un film : `namesake` (un autre film porte ce nom la même année) et `identified` (versions qui portent l'identifiant du film) |
| `POST /library/additions` | Ajout à la main. Corps : `mediaType`, `tmdbId`, et `force` pour ajouter un titre que les indexeurs n'ont pas (sans lui : `422 no_source`, avec `found`, `underLimit`, `limitGb` en détails). Pour un film qui a un homonyme : `422 no_identified_source` si aucune version acceptée par Radarr ne porte son identifiant ; `force` laisse alors Radarr choisir |
| `GET /library/additions?page=` | Journal des ajouts de tous les profils ; chaque entrée dit qui l'a faite (`addedBy`) |
| `GET /sharing` | Ce que le serveur partage, lu dans qBittorrent : `status` (`not_configured`, `read`), `uploadedGb` et `ratio` (ceux des fichiers listés), `allTimeUploadedGb` et `allTimeRatio` (depuis l'installation de qBittorrent, torrents supprimés compris) et `files`, les fichiers complets, ceux où le partage compte le plus d'abord : `name`, `mediaType?`, `seeders?`, `leechers?`, `fewSources`, `ratio`, `uploadedGb`, `indexer?` (l'indexeur où Radarr ou Sonarr l'a pris). `502 qbittorrent_…` s'il ne répond pas |

Forme d'un titre dans les réponses :

```json
{
  "mediaType": "tv",
  "tmdbId": 30991,
  "title": "Cowboy Bebop",
  "originalTitle": "カウボーイビバップ",
  "year": 1998,
  "isAnime": true,
  "genres": ["Animation", "Science-Fiction"],
  "seasons": 1,
  "episodes": 26,
  "tmdbRating": 8.5,
  "posterUrl": "https://image.tmdb.org/t/p/w342/….jpg",
  "overview": "…",
  "library": { "status": "absent", "step": null, "progress": null },
  "fiche": null
}
```

`library.status` : `absent`, `available`, `downloading`, `wanted`, `unknown` (service
non réglé ou injoignable).

`library.step` précise `wanted` (`searching`, `waiting`) et `downloading` (`queued`,
`downloading`, `stalled`, `paused`, `importing`, `blocked`) ; `null` quand le serveur ne
sait pas ([06-connecteurs.md](06-connecteurs.md), section 5).

`library.progress` vaut `null`, ou un objet `{ "percent", "episodesAvailable",
"episodesTotal", "bytesPerSecond", "secondsLeft", "sources", "searchEpisode",
"searchEpisodes" }` : la part reçue d'un téléchargement, pour une série les épisodes
présents sur ceux qui sont surveillés, pour un téléchargement qui avance sa vitesse, le
temps restant et les sources connectées (vitesse et sources : avec qBittorrent
seulement), et pour une série en cours de recherche l'épisode que Sonarr demande aux
indexeurs et le nombre d'épisodes de sa saison.

Précisions :

- `seasons` et `episodes` ne sont connus que dans le détail d'un titre ; ils valent
  `null` dans les résultats d'une recherche.
- Le détail ajoute de quoi remplir la page d'un titre :
  - `runtimeMinutes` (films), `directors`, `tagline`, `releaseDate` (`AAAA-MM-JJ`),
    `countries` (codes à deux lettres, `JP`), `originalLanguage` (code à deux lettres,
    `ja`), `tmdbVotes` (nombre de votes derrière `tmdbRating`) ;
  - `backdropUrl`, l'image large du haut de page, et `images`, 10 autres images larges
    au plus ;
  - `trailer`, `null` ou `{ "name", "url", "thumbnailUrl" }` : la bande-annonce sur
    YouTube ;
  - `cast`, 12 personnes au plus : `{ "name", "character", "photoUrl" }`.

  Les noms de pays et de langue sont écrits par l'application, dans sa langue.
- `fiche` apparaît à l'étape 4, avec les fiches.
- La recherche rend `{ "items", "page", "totalPages" }`, 20 résultats par page.
- `POST /library/additions` rend `201` avec l'entrée du journal : `id`, `title`,
  `service`, `outcome` (`added` ou `failed`), `errorCode`, `createdAt`. Le journal rend
  ces entrées par pages de 20, la plus récente d'abord. Une tentative qui échoue du côté
  de Radarr ou de Sonarr y est gardée ; un refus par une règle (déjà présent, espace
  insuffisant, réglage manquant) ne l'est pas.

## 5. Discussions

| Méthode et chemin | Rôle |
|---|---|
| `GET /conversations?page=` | Liste des discussions du profil, la plus récente d'abord |
| `POST /conversations` | Crée une discussion vide. Corps optionnel : `provider`, `model`. Pour un membre, un fournisseur connecté par abonnement rend `403 provider_reserved` ; sans fournisseur nommé, il reçoit le premier payé à l'usage |
| `GET /conversations/{id}` | Messages, activité des outils, propositions avec leur état courant |
| `DELETE /conversations/{id}` | Supprime la discussion et sa session d'agent |
| `POST /conversations/{id}/messages` | Envoie un message. **La réponse est un flux d'événements** |
| `POST /conversations/{id}/cancel` | Interrompt le tour en cours |
| `POST /titles/{mediaType}/{tmdbId}/review-interview` | Démarre un entretien d'avis sur ce titre. Corps optionnel : `provider`, `model`, comme pour une discussion. Rend une discussion de `kind: "review"` |
| `POST /conversations/{id}/review-draft` | Entretien d'avis : demande l'avis tout de suite. **La réponse est un flux d'événements** |

### Flux d'un tour

`POST /conversations/{id}/messages` avec `{ "text": "…" }` répond en
`text/event-stream`. L'application le lit avec le `fetch` d'Expo.

| Événement | Données | Sens |
|---|---|---|
| `message.started` | `userMessageId`, `assistantMessageId`, `reviewDraft` | Le tour commence. `userMessageId` est nul quand le tour n'a pas de message de la personne |
| `text.delta` | `text` | Morceau de texte à ajouter à la réponse |
| `tool.started` | `callId`, `name` | Un outil démarre ; l'application affiche un libellé traduit selon `name` |
| `tool.finished` | `callId`, `ok`, `summary` | L'outil a fini |
| `proposals` | `items` : propositions complètes (titre, raison, rang, état) | Remplace toute série déjà reçue dans ce tour |
| `message.completed` | `usage` | Fin normale |
| `message.failed` | `code`, `retryable` | Fin en erreur ; le texte et les propositions déjà reçus restent valables |

Un commentaire vide est envoyé toutes les 15 secondes pour garder la connexion ouverte.

Si la connexion tombe pendant un tour, ou si l'application passe en arrière-plan, le
tour continue côté serveur. Au retour, l'application recharge
`GET /conversations/{id}` : le message y figure avec `status: "streaming"` puis son état
final. Pas de reprise de flux dans la première version **[Proposé]**.

Refus avant le flux : `409 turn_in_progress`, `429 daily_limit_reached`,
`422 setting_missing` (aucun fournisseur connecté).

Un tour interrompu par l'utilisateur se termine par `message.failed` avec le code
`turn_cancelled`.

### Entretien d'avis

Un entretien d'avis est une discussion de `kind: "review"`, attachée à un titre. Les
messages s'y envoient comme ailleurs. Le serveur décide de ce que fait chaque tour, et
`message.started` le dit avec `reviewDraft` :

- `false` : la réponse est une question. Cinq au plus.
- `true` : la réponse est l'avis rédigé. C'est le cas après cinq questions, après
  `POST …/review-draft`, puis pour tout message suivant, qui fait réécrire l'avis.
  Quand le modèle a autre chose à dire que l'avis (il lui manque un fait, le message
  ne porte pas sur l'avis), `message.started` est envoyé une seconde fois avec
  `reviewDraft` à `false` avant le texte : la réponse est alors un message.

Chaque message de `GET /conversations/{id}` porte aussi `reviewDraft`. L'avis ne
s'enregistre que par `PUT /titles/{mediaType}/{tmdbId}/fiche`, sur appui de la
personne. Un entretien n'est pas listé par `GET /conversations` et est supprimé un jour
après son dernier message. `POST …/review-draft` sur une autre discussion rend
`400 validation_failed`.

Dans `GET /conversations`, chaque discussion porte un résumé de ce qu'elle a proposé :
`proposals: { "count", "added", "titles" }`, les trois premiers titres. L'historique
de l'application s'en sert pour retrouver une proposition passée.

### Discussion à plusieurs

`POST /conversations/{id}/messages` accepte `mentions`, les identifiants des profils
que le message invite. Seule la personne qui a ouvert la discussion invite, cinq
personnes au plus ; un profil inconnu ou retiré, ou une invitation venant d'un invité,
rend `400 validation_failed`. Un entretien d'avis n'accepte aucune mention.

- Une discussion porte `openedBy` et `participants` (`id`, `name`). Chaque message
  d'une personne porte `author`.
- Un profil invité voit la discussion dans `GET /conversations`, la lit, y écrit,
  interrompt un tour, et lit ou confirme ses propositions. `DELETE` lui répond `404`.
- Un invité écrit avec le fournisseur de la discussion, abonnement compris : la règle
  `provider_reserved` ne vaut que pour la personne qui a ouvert la discussion.
- Un profil ni auteur ni invité reçoit `404` partout.

## 6. Propositions

| Méthode et chemin | Rôle |
|---|---|
| `GET /proposals/{id}` | État courant |
| `POST /proposals/{id}/confirm` | **Ajoute le titre.** Sans corps. `?force=true` l'ajoute même si les indexeurs n'ont rien (sans lui : `422 no_source`, la proposition reste ouverte ; de même `422 no_identified_source` pour un film qui a un homonyme) |
| `POST /proposals/{id}/dismiss` | Écarte la proposition |

Réponse de `confirm` :

```json
{
  "proposal": { "id": "…", "status": "added" },
  "addition": { "service": "sonarr", "serviceId": 12, "monitored": "firstSeason" }
}
```

Contrôles de `confirm`, dans l'ordre ; le premier qui échoue arrête tout :

1. la proposition existe, est `proposed` ou `failed`, et n'est pas expirée → sinon `409`,
   avec le code `proposal_expired` ou `proposal_not_open` ;
2. le service visé est réglé (adresse, clé, profil, dossier) → sinon `422 setting_missing` ;
3. le titre est toujours absent → sinon `409 already_in_library`, et la proposition passe
   à l'état constaté ;
4. l'espace libre du dossier dépasse le seuil → sinon `422 not_enough_disk_space` ;
5. pour une série, l'identifiant TVDB est trouvé → sinon `422 tvdb_id_missing` ;
6. l'ajout est envoyé ; le résultat est écrit dans `additions`.

`POST /library/additions` applique les contrôles 2 à 6.

Un ajout va à son terme même si le téléphone cesse d'attendre la réponse : le résultat
est écrit dans `additions` et la proposition ne reste pas `adding`. Il peut durer plus
d'une minute (indexeurs, puis Radarr ou Sonarr) : l'application attend ces deux appels,
et la lecture des sources, 120 secondes au lieu de 15.

Une proposition ne porte qu'un identifiant : le client ne peut pas changer le titre, le
profil ou le dossier au moment de confirmer.

## 7. Bibliothèque et fiches

| Méthode et chemin | Rôle |
|---|---|
| `GET /library?type=&watch=&rated=&sort=&page=` | Titres possédés, lus dans Radarr et Sonarr, 20 par page. Chacun porte son état, sa fiche éventuelle et `addedAt`. `watch` : `watched`, `in_progress` ou `unwatched` ; `sort` : `added` (défaut, dernier ajouté en premier) ou `title` |
| `GET /fiches?type=&rated=&owned=&sort=&page=` | Liste des fiches. `owned=false` rend les titres « vus ailleurs » : notés ou vus, mais absents de la bibliothèque |
| `GET /fiches/{id}` | Détail |
| `PUT /titles/{mediaType}/{tmdbId}/fiche` | Crée ou met à jour. Corps : `rating` (entier de 1 à 10, ou `null`), `review`, `watchedAt` |
| `DELETE /fiches/{id}` | Supprime |
| `POST /jellyfin/sync` | Lance un import et attend sa fin. Rend `{ "created", "updated", "ignored", "lastSyncAt" }` : fiches créées, fiches mises à jour, éléments vus laissés de côté faute d'identifiant connu de TMDB. `422 setting_missing` si Jellyfin n'est pas connecté, `502 jellyfin_unauthorized` si le jeton n'est plus valable |
| `POST /rag/reindex` | Recalcule tous les vecteurs et rend `{ "indexed": n }`. `422 option_disabled` si le RAG n'est pas activé sur le serveur ; `502` avec `rag_unauthorized`, `rag_unreachable` ou `rag_invalid_response` si le fournisseur ne répond pas comme attendu |

`GET /library` rend `{ "items", "page", "totalPages", "total", "unread" }` :

- un titre est « vu » quand il a une fiche (notée par la personne, ou créée par l'import
  Jellyfin) ; `rated=false` garde les titres sans note, vus ou non ;
- les titres sont décrits par TMDB, dans la langue du réglage. Si TMDB ne répond pas, un
  titre garde le nom, l'année et l'état que donne son service, sans affiche ;
- le tri par titre suit le nom écrit dans Radarr et Sonarr, pas le titre traduit ;
- `unread` nomme les services demandés qui n'ont rien rendu, parce qu'ils ne sont pas
  réglés ou ne répondent pas : `["radarr"]`. L'application le dit au lieu de montrer une
  liste vide ;
- Sonarr ne donne pas toujours l'identifiant TMDB d'une série. Askarr le retrouve alors
  sur TMDB par l'identifiant TVDB, ou IMDb à défaut. Une série que TMDB ne connaît sous
  aucun des deux n'est pas listée.

`GET /fiches?owned=false` : un titre dont le service ne répond pas n'est dans aucune des
deux listes ; un service qui n'est pas réglé ne possède rien.

Le profil de goûts n'a pas de route : l'écran qui le montrait a été retiré le 2026-12-03.
Il reste un outil de l'agent (`get_taste_profile`, voir [03-agent.md](03-agent.md)).

## 8. Évolution

Une application installée depuis un magasin ne se met pas à jour en même temps que le
serveur. L'API doit donc rester compatible avec les versions d'application encore en
circulation.

- Le serveur annonce `minAppVersion` ; il n'est relevé que pour une rupture.
- Le préfixe `/v1` ne change que pour une rupture.
- Un champ ajouté n'est pas une rupture : les clients ignorent les champs inconnus.
- Un nouveau type d'événement dans le flux n'est pas une rupture : les clients ignorent
  les événements inconnus.
