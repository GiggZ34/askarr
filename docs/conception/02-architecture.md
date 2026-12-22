# Architecture

## 1. Vue d'ensemble

![Architecture d'Askarr : l'application mobile parle au serveur, qui contient l'agent et appelle Radarr, Sonarr, Jellyfin, TMDB et le fournisseur de modèle](architecture.svg)

La même chose en texte :

```
application mobile (Expo, TypeScript : iOS et Android)
        │
        │  HTTP + flux d'événements, sur le réseau local ou le réseau privé (Tailscale)
        ▼
serveur Askarr (Rust) ── chez le propriétaire, un conteneur
        │
        ├─► TMDB
        ├─► Radarr, Sonarr
        ├─► Jellyfin
        ├─► Voyage AI / Mistral (si RAG)
        ├─► base de données : SQLite par défaut, PostgreSQL ou MySQL au choix
        │
        └─► agent
             ├─ Claude Code, lancé en ligne de commande
             └─ Codex, lancé par `codex app-server`
                (abonnement connecté sur le serveur, ou clé d'API)
```

Le téléphone ne parle qu'au serveur d'Askarr. Il n'appelle jamais Radarr, Sonarr,
Jellyfin ni le fournisseur de modèle, et ne détient aucune de leurs clés. Seule
exception : il charge les affiches directement chez TMDB.

Deux langages, un par partie : **Rust pour tout le serveur, TypeScript pour
l'application**. Il n'y a ni Node ni Python sur le serveur.

## 2. Partage des rôles

| | Application | Serveur |
|---|---|---|
| Affichage, saisie, navigation | Oui | — |
| Règles (5 propositions, états, contrôles d'ajout) | — | Oui |
| Clés des services, connexion au modèle | — | Oui |
| Fiches, discussions, réglages | Copie d'affichage en mémoire | Référence |
| Données gardées sur le téléphone | Adresse du serveur, jeton d'appareil, langue | — |

Conséquence : perdre ou changer de téléphone ne fait rien perdre. On appaire le nouveau.

## 3. Modules du serveur

Un seul binaire. Les modules sont des modules Rust d'un même programme.

| Module | Rôle | Dépend de |
|---|---|---|
| `http` | Routes de l'API, jetons d'appareil, flux d'événements | tous les services |
| `auth` | Codes d'appairage, appareils | `store` |
| `settings` | Réglages et secrets chiffrés ; test des connexions | `store`, `connectors` |
| `connectors` | Clients TMDB, Radarr, Sonarr, Jellyfin, vecteurs. Aucune logique métier | — |
| `catalog` | Recherche et détail de titres, reconnaissance des animes, cache TMDB | `connectors`, `store` |
| `library` | État d'un titre dans Radarr/Sonarr ; **ajout** | `connectors`, `settings` |
| `fiches` | Notes, avis, import Jellyfin, profil de goûts | `connectors`, `store` |
| `reviews_index` | Vecteurs des avis et recherche sémantique (si RAG) | `connectors`, `store` |
| `agent` | Discussions, pilotage de Claude Code et de Codex, propositions | `tools` |
| `tools` | Les outils donnés au modèle, servis par un serveur MCP local | `catalog`, `library` (lecture), `fiches`, `reviews_index` |
| `jobs` | Tâches périodiques : import Jellyfin, purge, expiration | services |
| `store` | Accès à la base par des dépôts ; migrations ; SQLite, PostgreSQL ou MySQL | — |
| `cli` | Commandes d'administration : appairage, appareils, sauvegarde | `auth`, `store` |

### La frontière qui porte le garde-fou

- La seule fonction qui écrit dans Radarr ou Sonarr est `library::add`.
- Elle n'est appelée que par deux routes HTTP, toutes deux déclenchées par un appui de
  l'utilisateur : confirmation d'une proposition et ajout depuis la recherche à la main.
- Le module `tools` ne reçoit de `library` qu'un trait en lecture seule
  (`LibraryReader`), qui n'a pas de méthode d'ajout. Le compilateur garantit donc qu'un
  outil ne peut pas ajouter : ce n'est pas une convention, c'est le système de types.
- `library::add` n'est visible que du module `http` (visibilité restreinte de Rust).
- Le modèle ne voit que les outils listés dans [03-agent.md](03-agent.md). Aucun n'ajoute.

## 4. Déroulé d'une demande

1. L'application envoie le message : `POST /api/v1/conversations/{id}/messages`. La
   réponse est un flux d'événements.
2. `http` vérifie le jeton d'appareil et le plafond du jour, enregistre le message.
3. `agent` lance le programme du fournisseur réglé pour la discussion, avec les consignes
   d'Askarr et l'adresse de son serveur d'outils. Le modèle appelle les outils, qui
   s'exécutent dans le serveur d'Askarr :
   `search_titles`, `get_title`, `get_season`, `check_library`, `get_taste_profile`,
   `get_watch_history`, `search_reviews` (si RAG), puis `propose_titles`.
4. Chaque titre renvoyé par un outil est noté dans les **titres vus** de la discussion.
5. `propose_titles` contrôle la liste (5 au plus, titres vus uniquement), relit l'état
   de chaque titre et enregistre les propositions avec un identifiant.
6. Le serveur relaie à l'application le texte au fil de l'eau, l'activité des outils,
   puis les propositions.
7. L'utilisateur confirme : `POST /api/v1/proposals/{id}/confirm`.
8. `library::add` revérifie (proposition valide, titre toujours absent, espace libre),
   ajoute dans Radarr ou Sonarr, et renvoie l'état.

## 5. Choix techniques

Tous **[Proposé]**, sauf mention. Les versions exactes sont fixées à l'étape « socle ».

### Serveur (Rust)

| Sujet | Choix | Raison |
|---|---|---|
| Langage | Rust, édition stable courante | **[Décidé]** |
| Exécution asynchrone | Tokio | Standard de fait ; gère aussi les sous-processus |
| Serveur HTTP | Axum | Bâti sur Tokio ; flux d'événements intégré |
| Base de données | SeaORM, avec ses migrations | Une seule couche pour SQLite, PostgreSQL et MySQL **[Décidé]** pour le choix des trois bases |
| Appels sortants | `reqwest` | Clients TMDB, Radarr, Sonarr, Jellyfin, vecteurs |
| JSON et validation | `serde` ; `validator` pour les règles de champ | Types stricts à toutes les frontières |
| Description de l'API | `utoipa`, qui produit l'OpenAPI depuis les types Rust | Source des types de l'application |
| Outils de l'agent | `rmcp`, le kit MCP officiel pour Rust ; `schemars` pour les schémas | Un seul serveur d'outils pour Claude Code et Codex |
| Claude | Binaire Claude Code lancé en sous-processus (`claude -p`) | **[Vérifié]** La documentation prévoit ce mode pour les autres langages que TypeScript et Python |
| OpenAI | `codex app-server`, JSON-RPC sur entrée/sortie standard | **[Vérifié]** C'est ce qu'utilise T3 Code |
| Chiffrement | `aes-gcm`, `sha2`, `rand` | Secrets, empreintes de jetons |
| Journaux | `tracing`, sortie JSON | — |
| Ligne de commande | `clap` | Commandes `askarr pair`, `devices`, `backup` |
| Erreurs | `thiserror` | Erreurs typées par module |
| Tests | `cargo test` ; `wiremock` pour les faux services | Voir [08-exploitation.md](08-exploitation.md) |
| Qualité | `rustfmt`, `clippy` sans avertissement, `cargo deny` | — |

### Application (TypeScript)

| Sujet | Choix | Raison |
|---|---|---|
| Socle | Expo (React Native), une base de code pour iOS et Android | **[Décidé]** |
| Navigation | Expo Router | Navigation par fichiers, liens profonds |
| Types de l'API | Générés depuis l'OpenAPI du serveur (`openapi-typescript`) | Le serveur est la seule référence ; pas de types écrits deux fois |
| Données serveur | TanStack Query | Cache, rechargement, états de chargement |
| Flux de réponse | `fetch` d'Expo, qui lit une réponse au fil de l'eau | **[Vérifié]** essai n° 4, sur iOS et Android |
| Jeton d'appareil | `expo-secure-store` (Trousseau iOS, Keystore Android) | Hors des sauvegardes en clair |
| Langues | i18next + `expo-localization`, fichiers `fr` et `en` | Deux langues dès le départ |
| Images | `expo-image` | Cache des affiches |
| Style | NativeWind | Classes utilitaires |
| Construction | EAS Build ; TestFlight et piste de test Google | **[Décidé]** pour la distribution |
| Tests | Jest + React Native Testing Library ; Maestro pour les parcours | Voir [08-exploitation.md](08-exploitation.md) |
| Qualité | Biome | Lint et format |

### Ce que Rust change par rapport à une version TypeScript du serveur

- **Pas de bibliothèque d'agent** : la bibliothèque d'Anthropic qui pilote Claude Code
  n'existe qu'en TypeScript et en Python. Le serveur lance donc Claude Code lui-même et
  lit ses événements. C'est un peu plus de code à écrire, et l'essai n° 1 doit le valider.
- **Les outils passent par un serveur MCP local** au lieu de fonctions appelées
  directement. En contrepartie, le même serveur d'outils sert Claude Code et Codex.
- **Les types de l'API sont générés** pour l'application au lieu d'être partagés.
- **Un seul binaire**, peu de mémoire, pas de Node dans l'image.
- **Le garde-fou est vérifié par le compilateur** (section 3).

## 6. Liaison entre le téléphone et le serveur

- **Adresse** : saisie à l'appairage, par exemple `http://media:5056`. Elle doit être
  joignable depuis le téléphone : même Wi-Fi, ou réseau privé (Tailscale) actif sur le
  téléphone.
- **HTTP sans chiffrement** sur le réseau local ou privé : cas normal d'un serveur
  domestique. iOS et Android le bloquent par défaut ; l'application déclare l'exception
  nécessaire et demande l'accès au réseau local. **[Vérifié]** essai n° 4 : sur iOS,
  l'exception limitée au réseau local ne couvre pas Tailscale ; l'application autorise
  donc le HTTP vers toute adresse (`NSAllowsArbitraryLoads`). Sur Android,
  `usesCleartextTraffic` suffit. Sur
  Tailscale, le trafic est chiffré par le réseau lui-même. Qui veut du HTTPS place un
  proxy devant le serveur ou utilise `tailscale serve`.
- **Flux de réponse** : lu par `fetch`, parce qu'il faut envoyer un `POST` et un en-tête
  d'autorisation.
- **Coupure** : si le téléphone perd le réseau ou met l'application en arrière-plan, le
  tour continue sur le serveur ; l'application recharge la discussion au retour.
- **Versions** : l'application annonce sa version, le serveur la sienne et la plus
  ancienne version d'application qu'il accepte. En cas d'écart, un écran dit lequel des
  deux mettre à jour.

## 7. Structure du dépôt

```
askarr/
├─ server/                    crate Rust, un binaire `askarr`
│  ├─ Cargo.toml
│  ├─ src/
│  │  ├─ main.rs
│  │  ├─ http/                routes, jetons d'appareil, flux d'événements
│  │  ├─ auth/
│  │  ├─ settings/
│  │  ├─ connectors/          tmdb, radarr, sonarr, jellyfin, embeddings
│  │  ├─ catalog/
│  │  ├─ library/
│  │  ├─ fiches/
│  │  ├─ reviews_index/
│  │  ├─ agent/               backends (claude, codex, fake), consignes
│  │  ├─ tools/               outils et serveur MCP local
│  │  ├─ jobs/
│  │  ├─ store/               entités, dépôts
│  │  └─ cli/
│  ├─ migration/              migrations SeaORM
│  └─ tests/                  faux services, scénarios
├─ mobile/                    application Expo
│  ├─ app/                    écrans (Expo Router)
│  ├─ src/                    components, api (types générés), i18n
│  └─ e2e/                    parcours Maestro
├─ api/
│  └─ openapi.json            produit par le serveur, suivi dans le dépôt
├─ docs/
│  └─ conception/
├─ docker/                    Dockerfile, compose.yaml d'exemple
└─ .github/workflows/
```

Le serveur reste un seul crate tant que la compilation reste rapide ; il se découpera en
plusieurs crates d'un même espace de travail si besoin.

## 8. Conventions de code

- Code, commentaires, messages de commit et README en anglais.
- Les connecteurs ne renvoient jamais les objets bruts des services : chacun traduit vers
  des types d'Askarr, validés à la frontière.
- Une erreur d'un service externe devient une erreur typée (`ServiceUnavailable`,
  `Unauthorized`, `NotFound`, `Conflict`) avec le nom du service ; l'API la rend avec un
  code stable que l'application traduit.
- Pas d'état global caché : les services reçoivent leurs dépendances à la construction,
  sous forme de traits, ce qui permet de leur donner de faux connecteurs et des dépôts en
  mémoire dans les tests.
- Pas de `unwrap` ni de `expect` hors des tests ; pas de bloc `unsafe`.
- Aucune requête SQL propre à une base : tout passe par `store`.
- Aucune règle métier dans l'application : états, contrôles et libellés d'erreur
  viennent du serveur.
