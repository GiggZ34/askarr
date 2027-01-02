# Connecteurs

Un connecteur par service. Chacun expose une interface TypeScript étroite, traduit les
réponses vers les types d'Askarr et valide ce qu'il reçoit. Aucun ne contient de règle
métier.

Les mentions **[Vérifié]** viennent d'appels en lecture faits le 2026-12-02 sur
l'installation de test : Radarr 7.0.3.10918, Sonarr 4.0.20.3014, Jellyfin 12.4.0.
Aucun ajout n'a été envoyé pendant ces vérifications.

## 1. Règles communes

- Délai d'attente : 10 secondes par appel, 30 secondes pour un ajout.
- Un seul nouvel essai, uniquement pour une lecture qui échoue par coupure réseau ou
  réponse `502`, `503`, `504`. **Jamais de nouvel essai automatique sur un ajout.**
- Les adresses viennent des paramètres. Le connecteur accepte une adresse de réseau
  local : c'est le cas normal.
- Chaque appel est journalisé avec le service, le chemin, le statut et la durée, sans
  clé ni corps.

## 2. TMDB

Base : `https://api.themoviedb.org/3`. Authentification par jeton de lecture
(`Authorization: Bearer …`). **[Vérifié]** le 2026-12-03 avec le jeton du propriétaire :
tous les appels du tableau répondent.

Deux précautions tirées de cette vérification ([10-essais.md](10-essais.md)) :

- le filtre de durée de la découverte (`with_runtime.lte`) laisse passer des films trop
  longs : la durée est recontrôlée sur le détail avant de proposer ;
- `/similar` rend des titres sans rapport : pour « dans l'esprit de », Askarr utilise
  `/recommendations`.

| Besoin | Appel |
|---|---|
| Recherche par texte | `GET /search/multi`, `/search/movie`, `/search/tv` |
| Découverte par critères | `GET /discover/movie`, `/discover/tv` avec `with_genres`, `primary_release_date.gte/lte` ou `first_air_date.gte/lte`, `with_runtime.lte`, `with_origin_country`, `sort_by`, `vote_count.gte` |
| Tendances de la semaine | `GET /trending/all/week`, `/trending/movie/week`, `/trending/tv/week` ; la liste mêlée contient aussi des personnes, écartées. **[Vérifié]** le 2026-12-04 |
| Films à venir | `GET /movie/upcoming` avec `region` ; la réponse porte en plus les dates couvertes. **[Vérifié]** le 2026-12-04 |
| Titres proches | `GET /{movie\|tv}/{id}/recommendations`, `/similar` |
| Détail | `GET /{movie\|tv}/{id}?append_to_response=external_ids,credits,videos,images`, avec `include_image_language=null` (images sans texte) et `include_video_language={langue},en` |
| Identifiant TVDB | `external_ids.tvdb_id` du détail d'une série |
| Retrouver un titre par TVDB ou IMDb | `GET /find/{id}?external_source=tvdb_id` ou `imdb_id` : sert à compléter les séries dont Sonarr ne donne pas l'identifiant TMDB (réponse gardée un jour) |
| Liste des genres | `GET /genre/movie/list`, `/genre/tv/list` (gardée 7 jours) |

- **Langue** : paramètre `language` selon le réglage (`fr-FR` ou `en-US`).
- **Anime** : TMDB n'a pas de type « anime ». Règle d'Askarr : genre Animation (16) **et**
  pays d'origine `JP`, ou à défaut langue d'origine `ja`.
- **Qualité des résultats de découverte** : `vote_count.gte=50` par défaut, pour écarter
  les fiches presque vides.
- **Affiches** : `https://image.tmdb.org/t/p/w342{poster_path}`, chargées par l'application.
- **Autres images du détail** : image de fond en `w1280`, 10 images larges au plus en
  `w780`, portraits de la distribution en `w185`.
- **Bande-annonce** : parmi `videos.results`, une vidéo hébergée par YouTube, une
  bande-annonce avant une annonce courte (`Teaser`), dans la langue du réglage avant
  l'anglais, officielle avant non officielle. Askarr en donne l'adresse et la vignette
  (`https://img.youtube.com/vi/{key}/hqdefault.jpg`) ; l'application ouvre YouTube.
- **Cache** : 1 heure pour une recherche, 24 heures pour un détail.
- **Mention obligatoire**, dans « À propos » : logo TMDB et la phrase « This product
  uses the TMDB API but is not endorsed or certified by TMDB. »

## 3. Radarr

En-tête `X-Api-Key`. Base : `{url}/api/v3`.

| Besoin | Appel | État |
|---|---|---|
| Test de connexion | `GET /system/status` → `version`, `appName` | **[Vérifié]** |
| Fiche d'un film par TMDB | `GET /movie/lookup?term=tmdb:{id}` → liste d'un élément | **[Vérifié]** |
| Idem, forme directe | `GET /movie/lookup/tmdb?tmdbId={id}` → un objet | **[Vérifié]** |
| Présence d'un film | `GET /movie?tmdbId={id}` → `[]` si absent | **[Vérifié]** |
| Toute la bibliothèque | `GET /movie` → `tmdbId`, `hasFile`, `monitored`, `status`, `sizeOnDisk` | **[Vérifié]** |
| Profils de qualité | `GET /qualityprofile` → `id`, `name` (6 profils sur l'installation de test) | **[Vérifié]** |
| Dossiers racine | `GET /rootfolder` → `path`, `freeSpace`, `accessible` | **[Vérifié]** |
| File de téléchargement | `GET /queue?page=&pageSize=` → `records`, `totalRecords` ; `GET /queue/details` | **[Vérifié]** |
| Ajout | `POST /movie` → `201` | **[Vérifié]** essai n° 3 |
| Ajout en double | `400`, `errorCode: "MovieExistsValidator"` | **[Vérifié]** essai n° 3 |
| Profil inexistant | `400`, `errorCode: "QualityProfileExistsValidator"` | **[Vérifié]** essai n° 3 |
| Indexeur d'un téléchargement | `GET /history/movie?movieId={id}&eventType=1` → les téléchargements pris pour un film : `date`, `downloadId`, `data.indexer` ; `GET /history?page=1&pageSize=1000&eventType=1` → les mêmes pour tous les films, dans `records` | **[Vérifié]** le 2026-12-06 |
| Films du même nom | `GET /movie/lookup?term={nom} {année}` → `tmdbId`, `title`, `originalTitle`, `year` | **[Vérifié]** le 2026-12-06 |
| Versions d'un film | `GET /release?movieId={id}` → dans l'ordre que Radarr préfère : `guid`, `indexerId`, `tmdbId`, `imdbId` (nombres, 0 si l'indexeur ne dit rien), `rejected` | **[Vérifié]** le 2026-12-06 |
| Télécharger une version | `POST /release` avec `guid` et `indexerId` | **[Vérifié]** le 2026-12-06 |
| Retirer un film | `DELETE /movie/{id}` | **[À vérifier]** |
| Limite de taille | `GET /customformat`, `GET /customformat/schema`, `POST` ou `PUT /customformat[/{id}]`, `DELETE /customformat/{id}`, `PUT /qualityprofile/{id}` | **[Vérifié]** le 2026-12-04 |

Corps de l'ajout : l'objet rendu par `lookup`, complété par

```json
{
  "qualityProfileId": 4,
  "rootFolderPath": "/data/media/movies",
  "monitored": true,
  "minimumAvailability": "released",
  "addOptions": { "searchForMovie": true }
}
```

**Film qui a un homonyme.** Radarr reconnaît une version à son nom et à son année : avec
deux films du même nom la même année, il peut télécharger l'autre. Askarr cherche donc
les homonymes avec `GET /movie/lookup` (même nom sans casse ni ponctuation, même année,
autre identifiant). S'il y en a un, le film est ajouté avec `monitored: false` et
`searchForMovie: false`, puis Askarr lit `GET /release`, prend la première version non
refusée dont `tmdbId` ou `imdbId` est celui du film, et l'envoie à `POST /release`. Sans
une telle version, le film est retiré de Radarr et l'ajout est refusé
(`no_identified_source`). Si Radarr ne répond pas à la recherche d'homonymes, le film
est ajouté comme les autres.

## 4. Sonarr

En-tête `X-Api-Key`. Base : `{url}/api/v3`. Sonarr identifie les séries par **TVDB**.

| Besoin | Appel | État |
|---|---|---|
| Test de connexion | `GET /system/status` | **[Vérifié]** |
| Fiche d'une série par TVDB | `GET /series/lookup?term=tvdb:{id}` | **[Vérifié]** |
| Fiche d'une série par TMDB | `GET /series/lookup?term=tmdb:{id}` → rend aussi `tvdbId` | **[Vérifié]** |
| Indexeur d'un téléchargement | `GET /history/series?seriesId={id}&eventType=1` et `GET /history?…&eventType=1`, comme chez Radarr | **[Vérifié]** le 2026-12-06 : les appels répondent ; aucun téléchargement à lire |
| Présence d'une série | `GET /series?tvdbId={id}` → `[]` si absente | **[Vérifié]** |
| Toute la bibliothèque | `GET /series` | **[Vérifié]** (liste vide sur l'installation de test) |
| Profils, dossiers, file | `GET /qualityprofile`, `/rootfolder`, `/queue` | **[Vérifié]** |
| Ajout | `POST /series` → `201` | **[Vérifié]** essai n° 3 |
| Ajout en double | `400`, `errorCode: "SeriesExistsValidator"` | **[Vérifié]** essai n° 3 |
| Limite de taille | `GET /qualitydefinition`, `PUT /qualitydefinition/{id}` | **[Vérifié]** le 2026-12-04 |

Constats utiles :

- La recherche `tmdb:{id}` fonctionne et rend l'identifiant TVDB. La conversion
  TMDB → TVDB se fait donc par Sonarr lui-même ; `external_ids` de TMDB sert de secours.
- Le profil de langue est obsolète dans cette version (`/languageprofile` rend un seul
  profil nommé « Deprecated »). Askarr ne le règle pas et renvoie la valeur reçue de
  `lookup`.
- `lookup` rend `seriesType: "standard"` même pour un anime : c'est Askarr qui décide du
  type avec sa règle TMDB.
- `lookup` rend la liste des saisons (`seasonNumber`, `monitored`).

Corps de l'ajout : l'objet rendu par `lookup`, complété par

```json
{
  "qualityProfileId": 4,
  "rootFolderPath": "/data/media/tv",
  "monitored": true,
  "seasonFolder": true,
  "seriesType": "anime",
  "monitorNewItems": "none",
  "addOptions": { "monitor": "firstSeason", "searchForMissingEpisodes": true }
}
```

`seriesType` vaut `anime` ou `standard`. Pour un anime, le profil et le dossier réservés
aux animes sont utilisés s'ils sont réglés.

Constats de l'essai n° 3 :

- `monitor: "firstSeason"` fonctionne : sur une série à 5 saisons, seule la saison 1 est
  surveillée. Sonarr l'applique quelques secondes **après** avoir répondu : la réponse de
  l'ajout montre encore toutes les saisons surveillées et ne doit pas être affichée.
- `monitorNewItems` vaut `"all"` par défaut : sans `"none"`, une saison annoncée plus
  tard serait surveillée d'office.

## 5. État d'un titre en bibliothèque

Pour afficher l'état de 20 résultats sans 20 appels, `library` charge `GET /movie` et
`GET /series` en entier, les indexe par identifiant et les garde 60 secondes en mémoire,
15 secondes tant qu'un titre est cherché ou en téléchargement. Un ajout réussi vide ce
cache.

| État Askarr | Radarr | Sonarr |
|---|---|---|
| `absent` | aucun film avec ce `tmdbId` | aucune série avec ce `tmdbId` ou ce `tvdbId` |
| `available` | `hasFile = true` | au moins un fichier d'épisode ; le détail indique « x épisodes sur y » |
| `downloading` | une entrée de la file porte ce film ; pourcentage tiré de `size` et `sizeleft` | idem pour un épisode de la série |
| `wanted` | présent, surveillé, sans fichier ni téléchargement | idem |
| `unknown` | le service ne répond pas | idem |

Avant un ajout, la présence est relue par l'appel ciblé (`?tmdbId=` ou `?tvdbId=`), sans
passer par le cache.

**Étape.** `wanted` et `downloading` sont précisés par une étape, lue au même moment :

| Étape | Ce qui la donne |
|---|---|
| `searching` | `GET /command` liste une recherche en attente ou en cours (`status` `queued` ou `started`, `name` contenant `Search`) dont le corps nomme le titre : `movieIds` chez Radarr, `seriesId` chez Sonarr. **[Vérifié]** le 2026-12-06 sur Sonarr (`MissingEpisodeSearch`, qui cherche épisode par épisode) ; **[À vérifier]** sur Radarr |
| `waiting` | ni fichier, ni téléchargement, ni recherche, et le titre est suivi. Un titre non suivi n'a pas d'étape |
| `importing` | file : `trackedDownloadState` vaut `importPending`, `importing` ou `imported` |
| `blocked` | file : `trackedDownloadState` vaut `failed`, `failedPending` ou `importBlocked`, ou `importPending` avec un `trackedDownloadStatus` `warning` ou `error` |
| `queued`, `downloading`, `stalled`, `paused` | l'état du torrent dans qBittorrent, trouvé par le `downloadId` de la file (son empreinte) : `queuedDL`, `metaDL`… ; `downloading` ; `stalledDL` sans source connectée ; `pausedDL` ou `stoppedDL`. Un torrent complet que le service n'a pas encore pris donne `importing` |
| les mêmes, sans qBittorrent | le `status` de la file : `queued` ou `delay` ; `downloading` ; `warning` ; `paused` ; `completed` donne `importing`, `failed` donne `blocked` |

Pour une série, Sonarr cherche un épisode après l'autre et ne dit où il en est que dans
le `message` de sa commande : `Searching indexers for [Black Clover : S01E106 (106)]. 4
active indexers`. Askarr y lit la saison et l'épisode, et donne avec eux le nombre
d'épisodes suivis de cette saison (`seasons[].statistics.episodeCount`). C'est une
phrase de Sonarr, pas un champ : si elle change, l'étape reste `searching` sans
l'épisode. **[Vérifié]** le 2026-12-06.

Pour un téléchargement en cours, qBittorrent donne aussi la vitesse (`dlspeed`), le temps
restant (`eta`, 8640000 quand il ne sait pas) et les sources connectées (`num_seeds`).
Sans lui, le temps restant est le `timeleft` de la file. Une série qui télécharge
plusieurs épisodes prend l'étape de celui qui avance ; un pack de saison, listé une fois
par épisode, ne compte qu'une fois. Si `GET /command` ou qBittorrent ne répond pas,
l'étape est moins précise mais l'état reste lu.

Les états de la file et des torrents sont ceux que les services documentent : aucun
téléchargement n'était en cours pour les relever sur l'installation de test.
**[À vérifier]** au premier téléchargement.

**Indexeur.** Radarr et Sonarr gardent dans leur historique chaque téléchargement pris
(`eventType` 1, `grabbed`), avec l'indexeur et le `downloadId`, l'empreinte du torrent.
Le nom est donné sans le ` (Prowlarr)` que Prowlarr ajoute. La fiche d'un titre lit
l'historique de ce titre : pour un film, l'indexeur du dernier téléchargement pris, celui
qu'il a ou qu'il reçoit ; pour une série, chacun une fois. L'écran du partage lit les
mille derniers téléchargements des deux services et retrouve chaque fichier de
qBittorrent par son empreinte ; un fichier que ni Radarr ni Sonarr n'a pris n'a pas
d'indexeur.

**Espace disque** : `freeSpace` du dossier racine visé, lu par `GET /rootfolder` juste
avant l'ajout. Sur l'installation de test : 530 Go libres sur un volume de 537 Go. Askarr
compte un Go comme 1024³ octets, tailles et espace libre, comme Radarr, Sonarr et
qBittorrent l'affichent.

**Limite de taille** : le propriétaire peut fixer dans Askarr la taille maximale d'un
film et la taille maximale d'une heure d'épisode. Ni Radarr ni Sonarr n'ont ce réglage
tel quel ; Askarr l'écrit donc chez eux, où il vaut pour **tous** les titres, y compris
ceux ajoutés sans passer par Askarr. C'est le seul cas où Askarr modifie les réglages
d'un service.

- **Radarr** : un format personnalisé nommé `Askarr size limit`, fait d'une règle de
  taille (`SizeSpecification`, de la limite à 10 000 Go) prise dans la liste que Radarr
  rend lui-même, et noté `-10000` dans chaque profil de qualité. Une version plus grosse
  passe sous le score minimal du profil : Radarr la refuse. Retirer la limite supprime
  le format.
- **Sonarr** : sa règle de taille compte la sortie entière, donc une saison complète ;
  elle ne convient pas. Askarr règle la taille maximale de chaque qualité, que Sonarr
  compte en Mo par minute et applique aussi aux saisons (1,5 Go par heure = 25,6 Mo par
  minute). Une qualité dont la taille minimale dépasse la limite (un remux, la 4K) est
  laissée telle quelle. Retirer la limite retire ces maximums : les valeurs que Sonarr
  avait avant ne sont pas rétablies.
- La modification groupée de Sonarr (`PUT /qualitydefinition/update`) répond aussitôt
  mais n'est appliquée que cinq secondes plus tard environ ; Askarr modifie donc les
  qualités une à une, ce qui est immédiat.
- Un profil de qualité créé dans Radarr après coup ne refuse rien tant que la limite
  n'a pas été enregistrée de nouveau dans Askarr.

## 6. Jellyfin

Base : `{url}`. En-tête sur toutes les requêtes :

```
Authorization: MediaBrowser Client="Askarr", Device="Askarr server", DeviceId="<id stable de l'installation>", Version="<version>"[, Token="<jeton>"]
```

| Besoin | Appel | État |
|---|---|---|
| Test d'adresse | `GET /System/Info/Public` → `Version`, `ProductName` | **[Vérifié]** |
| Connexion | `POST /Users/AuthenticateByName` avec `Username`, `Pw` → `AccessToken`, `User.Id`, `User.Name`, `User.Policy.IsAdministrator` | **[Vérifié]** |
| Mauvais identifiants | même appel → `401` | **[Vérifié]** |
| Jeton encore valable | `GET /Users/Me` → `200`, ou `401` | **[Vérifié]** |
| Éléments de la bibliothèque | `GET /Items?userId=&Recursive=true&IncludeItemTypes=Movie,Series&Fields=ProviderIds&enableUserData=true` | **[Vérifié]** |
| Films vus | `GET /Items?userId=&Recursive=true&IncludeItemTypes=Movie&Filters=IsPlayed&Fields=ProviderIds&enableUserData=true&StartIndex=&Limit=500`, page après page jusqu'à `TotalRecordCount` | **[Vérifié]** (aucun film vu en entier sur l'installation de test) |
| Séries | même appel avec `IncludeItemTypes=Series`, sans filtre, et `Fields=ProviderIds,RecursiveItemCount` : une série en cours n'est pas « vue », le filtre l'écarterait | **[Vérifié]** pour la forme de la réponse, vide sur l'installation de test |
| Déconnexion | `POST /Sessions/Logout` → `204`, puis le jeton rend `401` | **[Vérifié]** |

Champs utiles d'un élément **[Vérifié]** sur des films :

```json
{
  "Name": "…", "Type": "Movie", "ProductionYear": 2026,
  "ProviderIds": { "Imdb": "tt…", "Tmdb": "969681" },
  "UserData": { "Played": false, "PlayCount": 2, "PlayedPercentage": 12.5,
                "LastPlayedDate": "2026-12-02T18:45:14.6604768Z", "IsFavorite": false }
}
```

Pour une série, l'import lit `RecursiveItemCount` (tous les épisodes),
`UserData.UnplayedItemCount` (ceux qui restent à voir) et `UserData.Played` (tous vus).
**[À vérifier]** sur un vrai serveur : l'installation de test n'a toujours aucune série
le 2026-12-04, ces champs sont donc écrits d'après l'API de Jellyfin et essayés contre le
faux Jellyfin seulement. Un champ absent ne fait pas échouer l'import : la série est
alors ignorée tant qu'elle n'est pas vue en entier.

### Règles d'import

| Élément Jellyfin | Fiche |
|---|---|
| Film avec `Played = true` | `watched`, `watched_at = LastPlayedDate` |
| Film commencé, non terminé | Aucune fiche |
| Série dont tous les épisodes sont vus | `watched` |
| Série avec au moins un épisode vu | `in_progress`, avec le nombre d'épisodes vus |
| Élément sans identifiant TMDB ni TVDB | Ignoré, compté dans le compte rendu de l'import |

- Correspondance : `ProviderIds.Tmdb` d'abord ; sinon `Tvdb` ou `Imdb` par `GET /find`
  de TMDB (un film n'a que `Imdb`). Le nom du site est lu sans tenir compte des
  majuscules.
- L'import ne modifie jamais une note ni un avis. Il met à jour l'état, la date et le
  nombre d'épisodes vus. Un titre « vu » ne redevient jamais « en cours », et la date la
  plus récente est gardée.
- Deux fichiers d'un même film ne font qu'une fiche : le visionnage le plus complet
  compte.
- Un import ne lit TMDB que pour les titres qu'Askarr ne connaît pas encore.
- Un titre qui disparaît de Jellyfin garde sa fiche.
- Déclenchement : à la connexion de Jellyfin, en arrière-plan ; puis selon la fréquence
  du réglage (6 heures par défaut, vérifiée toutes les 10 minutes) ; et sur demande. Un
  seul import tourne à la fois.
- Si le jeton rend `401`, l'import s'arrête et les paramètres affichent « reconnecter
  Jellyfin ».

### Un compte Jellyfin par profil

Le compte relié dans les réglages est celui du propriétaire : son historique va dans son
profil. Chaque autre personne se connecte à Askarr avec son propre compte du même
Jellyfin (`POST /Users/AuthenticateByName`, le mot de passe n'est pas gardé) ; Askarr
conserve le jeton de cette session et s'en sert pour lire **son** historique, vers
**son** profil. Le compte du propriétaire n'a pas besoin d'être administrateur.

- Chaque compte est annoncé à Jellyfin sous un identifiant d'appareil qui lui est
  propre (celui de l'installation, suivi d'une empreinte du nom du compte). **[À
  vérifier]** sur un vrai Jellyfin : il fermerait les autres sessions d'un même
  appareil à chaque connexion, ce qui couperait celle du propriétaire.
- Si le jeton d'un membre rend `401`, Askarr l'oublie : l'import de ce profil reprend à
  sa prochaine connexion.
- Essayé contre le faux Jellyfin seulement, qui tient plusieurs comptes.

## 6 bis. Prowlarr (facultatif)

En-tête `X-Api-Key`. Base : `{url}/api/v1`. Sert à savoir, avant un ajout, si les
indexeurs ont le titre. Sans Prowlarr, rien n'est vérifié et rien n'est refusé.

| Besoin | Appel | État |
|---|---|---|
| Test de connexion | `GET /system/status` → `appName`, `version` | **[Vérifié]** 3.1.0, le 2026-12-04 |
| Recherche par identifiant | `GET /search?type=movie\|tvsearch&query={TmdbId:603}&categories=2000\|5000` | **[Vérifié]** : seuls les indexeurs qui connaissent les identifiants répondent (un sur quatre sur l'installation de test), et exactement |
| Recherche par mots | `GET /search?type=search&query=Matrix 1999&categories=…` → `title`, `size`, `seeders`, `leechers`, `indexer`, `guid` | **[Vérifié]** : tous les indexeurs répondent, avec des titres étrangers à la demande |

Pour un titre, Askarr lance les trois recherches ensemble : par identifiant, par son nom
dans la langue du catalogue, par son nom d'origine. Ce que rend la recherche par
identifiant est gardé tel quel. Ce que rendent les recherches par mots est gardé si le
nom de la version est celui du titre : suivi de son année à un an près pour un film ;
en tête et suivi d'une saison, d'une année ou d'une langue pour une série. C'est une
**estimation**.

- **Sous la limite.** Pour un film, les versions sont comptées contre la taille maximale
  réglée dans Askarr. Pour une série, non : seul Sonarr sait calculer sa limite à l'heure.
- **Pas encore sorti.** Un titre dont la date est à venir n'est pas cherché.
- **Refus.** Un ajout, à la main ou d'une proposition, est refusé (`no_source`) quand
  rien n'est trouvé ou rien sous la limite ; `force` l'ajoute quand même. Si Prowlarr ne
  répond pas, l'ajout passe : Prowlarr aide, il ne barre pas la route.
- **Listes.** Les titres des recherches et des rayons sont vérifiés en arrière-plan, un
  toutes les deux secondes, et le résultat sert douze heures. Un titre dont on sait que
  les indexeurs n'ont rien n'est plus listé ; le rayon des films à venir n'est pas filtré.
- **Agent.** `propose_titles` refuse un titre absent de la bibliothèque et des
  indexeurs, et dit au modèle d'en proposer d'autres.

Mesuré le 2026-12-04 sur l'installation du porteur du projet, quatre indexeurs : 8 à
12 secondes par titre, six titres sur six reconnus (dont un film cherché sous son titre
français et son titre d'origine).

## 6 ter. qBittorrent (facultatif)

Base : `{url}/api/v2`. Sert à montrer ce que le serveur partage, et où en est un
téléchargement. qBittorrent n'a pas de
clé : Askarr ouvre une session avec le nom et le mot de passe à chaque lecture, et le
mot de passe est gardé chiffré comme une clé.

| Besoin | Appel | État |
|---|---|---|
| Session | `POST /auth/login`, corps `username`, `password` en formulaire, en-tête `Referer` → cookie `QBT_SID_…` | **[Vérifié]** 5.3.1, le 2026-12-04 : `204` et le cookie ; `401` si le mot de passe est faux |
| Test de connexion | `GET /app/version` → `v5.3.1` en texte | **[Vérifié]** ; `403` sans cookie |
| Totaux | `GET /sync/maindata` → `server_state.alltime_ul`, `up_info_speed`, `global_ratio` | **[Vérifié]** |
| Fichiers | `GET /torrents/info` → `name`, `category`, `size`, `progress`, `num_complete`, `num_incomplete`, `ratio`, `uploaded`, `downloaded` | **[Vérifié]** |
| Téléchargements | le même appel → `hash`, `state`, `dlspeed`, `eta`, `num_seeds` : l'étape d'un titre (section 5) | **[À vérifier]** |

- **Fichiers partagés.** Seuls les torrents complets (`progress` à 1) sont listés.
- **Ordre.** Le rapport des personnes en attente (`num_incomplete`) aux sources
  (`num_complete`) : plus il est grand, plus le partage compte. Un torrent dont le
  tracker n'a rien dit (`-1`) vient en dernier.
- **Peu de sources.** 20 sources ou moins.
- **Nom.** Les mots du nom du torrent avant l'année ou la saison, l'année entre
  parenthèses. C'est le nom de la version, pas le titre du catalogue.
- **Film ou série.** D'après la catégorie que Radarr et Sonarr donnent à leurs
  téléchargements (`radarr`, `tv-sonarr`…). Sans catégorie reconnue, rien n'est dit.
- **Totaux.** Ce qui est envoyé et le ratio sont ceux des fichiers listés : la somme de
  leurs `uploaded`, sur celle de leurs `downloaded`. qBittorrent ne compte pas par jour,
  et son `alltime_ul` vaut depuis son installation, torrents supprimés compris : il
  dépasse la somme des lignes dès qu'un torrent a été retiré (2,7 Go contre 81 Mo sur
  l'installation de test). Il est donné à part.
- **Adresse.** qBittorrent refuse (`401`) une demande dont le port n'est pas celui où il
  écoute : l'adresse donnée doit être la sienne, sans changement de port en chemin.

## 6 quater. Dispatcharr (facultatif)

En-tête `X-API-Key`. Sert à savoir quels films et quelles séries sont offerts en vidéo à
la demande (VOD). Askarr lit ce que Dispatcharr tient déjà ; il n'y écrit rien et ne lit
aucun flux.

| Besoin | Appel | État |
|---|---|---|
| Test de connexion | `GET /api/core/version/` → `version` (sans clé), puis une page des films, qui vérifie la clé | **[Doc]** lu dans le code de Dispatcharr ; essayé contre le faux service seulement |
| Films en VOD | `GET /api/vod/movies/?page=1&page_size=100` → `count`, `next`, `results[]` (`name`, `year`, `tmdb_id`) | **[Doc]** |
| Séries en VOD | `GET /api/vod/series/?page=1&page_size=100` | **[Doc]** |

- **Lecture entière.** Dispatcharr ne sait pas chercher un titre par son identifiant
  TMDB. Askarr lit les deux listes en entier, en arrière-plan : au démarrage, toutes les
  six heures, et quand le réglage change. Il ne garde en mémoire que les identifiants.
- **Sans identifiant, ignoré.** Un titre que la liste donne sans `tmdb_id` n'est pas
  reconnu. Le compte montré dans les réglages, lui, est celui de Dispatcharr.
- **Regarder.** Askarr ne lit rien lui-même. Dispatcharr dépose ses VOD dans Jellyfin
  comme une bibliothèque : quand Jellyfin est connecté et tient le titre, `vod.watchUrl`
  est l'adresse de sa page dans Jellyfin. Si l'adresse réglée de Jellyfin ne désigne que
  la machine (`localhost`), l'hôte de `ASKARR_PUBLIC_URL` la remplace ; sans lui, pas de
  lien. Jellyfin 12.4 ignore le filtre par identifiant : Askarr liste ses films et ses
  séries et les garde dix minutes.
- **Agent.** Les titres rendus par les outils portent `vod: true`. Le modèle propose
  d'abord ce qui se regarde tout de suite, et le dit.

## 7. Vecteurs (si RAG)

| Fournisseur | Appel | Dimension |
|---|---|---|
| Voyage AI | `POST https://api.voyageai.com/v1/embeddings` avec `model`, `input`, `input_type` (`document` ou `query`) | 1024 par défaut **[Vérifié]** dans la documentation |
| Mistral | `POST https://api.mistral.ai/v1/embeddings` avec `model: "mistral-embed"`, `input` | 1024 **[Vérifié]** dans la documentation |

Modèles par défaut : `voyage-4` pour Voyage AI (relu dans sa documentation le
2026-12-04 ; `voyage-3.5` y est rangé parmi les anciens modèles) et `mistral-embed` pour
Mistral.

Les deux fournisseurs rendent des vecteurs de 1024 valeurs. Ils ne sont pas comparables
entre eux pour autant : chaque vecteur est enregistré avec son fournisseur et son modèle,
et un changement de l'un ou de l'autre déclenche une réindexation complète.

- Texte indexé pour une fiche : titre, année, genres, note, avis.
- Une fiche sans avis n'est pas indexée.
- Les vecteurs sont enregistrés dans la base, quelle qu'elle soit ; ils sont chargés en
  mémoire pour la comparaison (voir [04-donnees.md](04-donnees.md)).
- Recherche : le vecteur de la requête est comparé en mémoire à tous les vecteurs du
  modèle courant (similarité cosinus). Pour quelques milliers d'avis, c'est immédiat.
- Le RAG s'active sur le serveur, par ses variables d'environnement. **Le serveur refuse
  de démarrer** s'il est activé sans fournisseur ou sans clé.
- Si la clé est refusée par le fournisseur, le serveur démarre quand même : l'option
  apparaît en erreur dans l'état du serveur, et l'outil `search_reviews` n'est pas
  déclaré tant que l'erreur dure.

## 8. Faux services pour les tests

Pour chaque service, un faux serveur HTTP local répond avec des réponses enregistrées
sur l'installation de test, nettoyées de tout identifiant. Le faux Radarr et le faux
Sonarr tiennent une petite bibliothèque en mémoire, de sorte qu'un ajout change bien le
résultat de la lecture suivante. Tout le parcours tourne ainsi sans aucun compte tiers.
