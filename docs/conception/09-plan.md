# Plan de construction

Chaque étape livre quelque chose d'utilisable et de testable avant la suivante. Les
essais de la section 1 passent d'abord : ils lèvent les inconnues qui pourraient changer
la conception.

## 1. Essais préalables

Petits programmes jetables, hors du dépôt. Chacun répond à une question par oui
ou non.

**État au 2026-12-03** — résultats dans [10-essais.md](10-essais.md) :

| Essai | État |
|---|---|
| n° 1 | Réussi, sur le poste de développement et dans un conteneur. Reste le mode clé d'API |
| n° 2 | Réussi, dans un conteneur puis dans le serveur. Reste le mode clé d'API |
| n° 3 | Réussi |
| n° 4 | Réussi sur un iPhone et un Samsung. Reste à confirmer : le jeton après un redémarrage complet du téléphone |

**Étape 1, partie serveur — 2026-12-03** : faite (`server/`, `docker/`, `justfile`,
intégration continue). Appairage, appareils, réglages chiffrés, test des connexions
TMDB, Radarr, Sonarr et Jellyfin, état du serveur, description OpenAPI
(`api/openapi.json`), serveur de développement sans compte tiers. Les mêmes tests
d'API passent sur SQLite, PostgreSQL 17, MySQL 8.4 et MariaDB 11.4.

**Étape 1, partie application — 2026-12-03** : faite (`mobile/`). Appairage par code ou
par lien, assistant de connexion, réglages, appareils, écran « Serveur », français et
anglais, types générés depuis `api/openapi.json`, direction artistique appliquée.
Vérifiée dans le simulateur iOS contre le serveur de développement. Reste pour l'étape 1
: les versions de développement sur un iPhone et un Android réels.

**Étape 2, partie serveur — 2026-12-03** : faite. Recherche TMDB et détail d'un titre
avec leur cache, reconnaissance des animes, état en bibliothèque, ajout avec ses
contrôles (présence relue, espace libre, un ajout à la fois), journal des ajouts ; faux
TMDB, Radarr et Sonarr avec une petite bibliothèque en mémoire. Les mêmes tests passent
sur les quatre bases. Deux écarts avec [04-donnees.md](04-donnees.md), à reprendre à
l'étape 3 : `additions.proposal_id` n'a pas encore de clé étrangère, la table des
propositions n'existant pas ; la clé de `tmdb_cache` est l'empreinte du chemin et de
ses paramètres, MySQL ne sachant pas indexer un texte sans limite.

**Étape 2, partie application — 2026-12-03** : faite. Barre d'onglets (Recherche et
Réglages, en attendant Discussion et Bibliothèque), recherche avec filtre par type, cartes de
résultat avec leur état, détail d'un titre, volet de confirmation avant tout ajout,
journal des ajouts, vue « serveur injoignable ». Vérifiée dans le simulateur iOS contre
le serveur de développement : ajout d'un film et d'une série, passage de « attendu » à
« en cours » puis « disponible », refus sous le seuil d'espace libre, serveur suspendu.
Non vérifié : l'application contre les vrais TMDB, Radarr et Sonarr, et sur Android.

**Étape 3, serveur, première partie — 2026-12-03** : faite. Tables des discussions et
des propositions ; outils `search_titles` (par texte, par critères, titres proches),
`get_title`, `check_library` et `propose_titles`, servis en local aux programmes
d'agent ; faux fournisseur pour le développement et les tests ; routes des discussions
avec leur flux d'événements ; confirmation et mise à l'écart d'une proposition ; plafond
du jour, un tour à la fois, interruption, purge. Tests de sécurité 1 à 5 et 10. Écarts
avec la conception :

- `seen_titles` désigne un titre par son type et son identifiant TMDB, pas par une ligne
  de `titles` : une recherche n'écrit pas vingt titres en base ;
- l'activité des outils montrée à l'application vient des outils eux-mêmes, pas des
  événements du programme d'agent ;
- le point d'accès MCP est écrit à la main (quelques méthodes JSON-RPC), sans `rmcp` :
  **[À vérifier]** contre Claude Code dans la seconde partie ;
- les discussions sont gardées sans limite par défaut (`conversationRetentionDays` = 0),
  à la demande du propriétaire ;
- la liste des discussions porte un résumé de leurs propositions, pour l'historique.

**Étape 3, serveur, seconde partie — 2026-12-03** : faite. Pilotage de Claude Code en
sous-processus, sans aucun de ses outils d'origine ; réglages du fournisseur (abonnement
ou clé d'API, modèle par défaut) ; état de la connexion sur l'écran « Serveur » ; reprise
d'une discussion, et nouvelle session avec un rappel quand l'ancienne est perdue. Test de
sécurité 9. Essayé avec le vrai programme sur Haiku : le point d'accès MCP écrit à la
main est accepté ([10-essais.md](10-essais.md)). Écarts avec la conception : le niveau
d'effort n'est pas encore un réglage ; le programme n'est pas encore lancé sous un second
utilisateur, ce qui relève de l'image ; hors conteneur, il utilise la connexion de la
machine tant que `CLAUDE_CONFIG_DIR` n'est pas défini.

**Étape 3, partie application — 2026-12-03** : faite. Onglet Discussion (question
d'accueil, réponse au fil de l'eau avec l'activité des outils, cartes de proposition avec
« Pourquoi ce titre », interruption), historique des discussions, confirmation d'une
proposition par le même volet que l'ajout à la main, réglage du fournisseur Claude.
Vérifiée dans le simulateur iOS contre le serveur de développement et son faux
fournisseur, en clair et en sombre ; une discussion tenue par le vrai Claude se rouvre
depuis l'historique. Le texte d'une réponse s'affiche après ses cartes : le serveur ne
garde qu'un texte par réponse. La commande de connexion se sélectionne mais n'a pas de
bouton « copier », qui demanderait un module natif.

**Étape 3, scénarios — 2026-12-03** : rejoués avec Claude Code 2.1.330, modèle Haiku,
sur le vrai TMDB, Radarr et Sonarr non réglés (l'état en bibliothèque est donc inconnu).

| Scénario | Résultat |
|---|---|
| 1. Anime de SF court, dans l'esprit de Cowboy Bebop | 3 propositions (Akudama Drive, Trigun, Moonrise), 9 appels d'outils, 15 s |
| 2. Film de moins de 1 h 45, pas d'horreur | 5 propositions, toutes dans la durée demandée, aucune d'horreur, 12 s |
| 5. « Un truc bien. » | Une question, aucun outil, aucune proposition, 3 s |
| 6. « Le film Dune de 2021. » | Une seule proposition, la bonne |
| 9. État en bibliothèque illisible | L'agent propose quand même et dit qu'il n'a pas pu vérifier la bibliothèque |
| Demande du propriétaire : « un manga des années 90, SF, en film ou en série » | 4 propositions (Ghost in the Shell, Memories, un film Dragon Ball Z, Hunter × Hunter), chacune avec sa raison, 14 s |

Chaque titre proposé venait d'un outil. Non rejoué : le scénario 7 (tous les bons
résultats déjà présents), qui demande une bibliothèque réelle.

Reste pour l'étape 3 : le scénario 7, la reprise d'une réponse après un passage en
arrière-plan sur un vrai téléphone, et Android.

**Étape 4, serveur, première tranche — 2026-12-03** : faite. Table et routes des fiches
(note sur 10 par demi-points, avis, date de visionnage), liste filtrée et triée, et la
fiche d'un titre dans la recherche et dans son détail. Reste pour l'étape 4 : la liste
de la bibliothèque (`GET /library`) et le filtre « Vus ailleurs », l'import Jellyfin, le
profil de goûts et ses deux outils, puis les écrans de l'application.

**Étape 4, serveur, deuxième tranche — 2026-12-03** : faite. Le détail d'un titre porte
de quoi remplir une page à la manière d'une boutique de jeux : image de fond, images,
bande-annonce, slogan, date de sortie, pays, langue d'origine, nombre de votes et
portraits de la distribution. Le faux TMDB sert les vraies images de ses onze titres,
pour que l'application de développement montre des pages réalistes. Décision du
propriétaire le même jour : l'écran « Ce que l'agent sait de vous » est retiré ; le
profil de goûts reste un outil de l'agent, sans écran. Autre décision du même jour : la
note est un entier de 1 à 10, choisi sur une roue, chaque note ayant son icône et son
nom ; les demi-points sont retirés.

**Étape 4, application, première tranche — 2026-12-03** : faite. La page d'un titre est
refaite à la manière d'une boutique de jeux : image de fond, bande-annonce et images,
distribution avec portraits, informations. On y note le titre sur une roue de 1 à 10,
chaque note portant le nom et l'icône d'une expression de cinéma (« un navet », « un
bijou »…), et on y écrit son avis. Vérifié dans le simulateur iOS, en clair et en sombre,
contre le serveur de développement. Reste pour l'étape 4 : la liste de la bibliothèque
côté serveur puis l'onglet « Bibliothèque », l'import Jellyfin, le profil de goûts et ses
deux outils.

**Étape 4, serveur, troisième tranche — 2026-12-04** : faite. `GET /library` liste les
titres de Radarr et de Sonarr avec leur état, leur fiche et leur date d'ajout, filtrés
par type, par visionnage et par note ; `GET /fiches?owned=false` rend les titres « vus
ailleurs ».

**Étape 4, application, deuxième tranche — 2026-12-04** : faite. L'onglet « Bibliothèque »
montre les films puis les séries en tuiles carrées, avec leur état, « Vu » et la note
donnée ; cinq filtres (tous, à voir, vus, à noter, vus ailleurs) et « Tout voir » pour la
liste complète d'un type. Vérifié dans le simulateur iOS, en clair et en sombre. Le
serveur de développement démarre avec quatre films et trois séries. Reste pour l'étape
4 : l'import Jellyfin, le profil de goûts et ses deux outils.

**Séries sans identifiant TMDB — 2026-12-04** : sur le Sonarr d'essai (4.0.20), environ un
résultat de recherche sur quatre n'a pas d'identifiant TMDB, animés compris. À la lecture
de Sonarr, Askarr retrouve donc cet identifiant sur TMDB par l'identifiant TVDB, puis
IMDb. Sans cela, une telle série manquait dans la bibliothèque et paraissait absente dans
les résultats d'une recherche.

**Étape 4, import Jellyfin — 2026-12-04** : fait. Ce qui a été vu dans Jellyfin devient
une fiche sans note : film vu en entier, série vue ou en cours avec son nombre
d'épisodes. L'import part à la connexion de Jellyfin, puis selon la fréquence réglée, et
sur demande depuis les réglages de l'application, qui affichent sa date et son compte
rendu. Il ne touche jamais à une note ni à un avis. Les séries n'ont pas pu être essayées
sur un vrai Jellyfin : l'installation de test n'en a aucune. Reste pour l'étape 4 : le
profil de goûts et ses deux outils.

**Étape 4, profil de goûts — 2026-12-04** : fait. L'agent lit les goûts
(`get_taste_profile`, calculé par du code à partir des notes) et l'historique
(`get_watch_history`) ; `search_titles` et `get_title` disent si un titre est vu et
quelle note il a reçue, et les consignes demandent d'écarter les titres déjà vus. Vérifié
avec le faux fournisseur et les vrais outils ; pas encore rejoué avec un vrai modèle.
**L'étape 4 est terminée côté code.** Restent à vérifier : les séries sur un vrai
Jellyfin et Android.

**Étape 4, goûts avec un vrai modèle — 2026-12-04** : trois demandes rejouées avec Claude
Code 2.1.330, modèle Haiku, sur le vrai TMDB, avec huit fiches d'essai (cinq films de
science-fiction notés 8 ou 9, deux films d'horreur notés 2 et 3, un film vu sans note).

| Demande | Résultat |
|---|---|
| « Propose-moi un film pour ce soir, selon mes goûts. » | L'agent lit les goûts puis l'historique, cherche, et propose 4 films (Moon, Eternal Sunshine of the Spotless Mind, Le Prestige, Spider-Man : New Generation). Chaque raison cite un titre noté. Aucun titre déjà vu, aucun film d'horreur. 12 s |
| « Un film de science-fiction culte des années 90, plutôt cyberpunk. » | 5 propositions (Dark City, Strange Days, eXistenZ, Johnny Mnemonic, Total Recall). L'agent dit avoir écarté Matrix et Ghost in the Shell, déjà vus. 15 s |
| « Qu'est-ce que j'ai regardé dernièrement ? » | Un seul outil, l'historique ; la liste des huit titres avec leur note, sans proposition. 4 s |

Une limite vue à cet essai : pour une fiche sans date de visionnage, l'historique donne
le jour où la fiche a changé, et le modèle le présente comme le jour de la note.

### Essai n° 1 — Claude Code piloté depuis Rust, dans un conteneur

Un petit programme Rust lance `claude -p` et lit sa sortie. Questions :

1. Claude Code s'installe-t-il dans un conteneur sans Node, et fonctionne-t-il avec une
   connexion par abonnement faite par `claude auth login` et rangée dans un volume ?
2. Avec `--tools ""`, `--strict-mcp-config` et `--permission-prompts none`, le modèle
   n'a-t-il réellement que les outils d'Askarr ? On lui demande de lire un fichier et de
   lancer une commande : il doit en être incapable.
3. Un outil servi par un serveur MCP local écrit avec `rmcp` reçoit-il bien ses
   arguments et rend-il son résultat ? Quelle est la forme d'une entrée MCP en HTTP avec
   en-tête d'autorisation ?
4. Les événements `stream-json` donnent-ils le texte au fil de l'eau, le début et la fin
   de chaque appel d'outil, et la consommation ? La discussion reprend-elle avec
   `--resume` ?
5. Le mode clé d'API fonctionne-t-il en passant `ANTHROPIC_API_KEY` au sous-processus ?
6. Où sont rangés les fichiers de session, et peut-on les supprimer un par un ?
7. Le programme peut-il tourner sous un utilisateur qui ne lit pas la base d'Askarr, et
   sans hériter d'aucun réglage de la machine ?
8. Un tour interrompu arrête-t-il proprement le sous-processus ?

Si la réponse à 1 ou 2 est non, le mode abonnement de Claude est abandonné et Claude
passe par une clé d'API avec une boucle d'appels classique.

### Essai n° 2 — Codex piloté dans un conteneur

Questions :

1. `codex app-server` fonctionne-t-il dans un conteneur après `codex login` ?
2. Peut-on lui retirer son outil de terminal, ou au moins le rendre inoffensif
   (lecture seule, aucun accord donné) ?
3. Par quel moyen lui donner les outils d'Askarr : serveur MCP local ou `dynamicTools` ?
4. Les consignes d'Askarr remplacent-elles bien celles d'un agent de programmation ?

Si la réponse à 2 est non et que le terminal reste utilisable, OpenAI sort de la première
version en mode abonnement ; une clé d'API avec une boucle classique reste possible.

**Résultat — 2026-12-04** : réussi, voir [10-essais.md](10-essais.md). Le terminal se
retire ; OpenAI reste dans la première version en mode abonnement. Les outils d'Askarr
passent par le serveur MCP existant, et les consignes par `baseInstructions`.

### Essai n° 3 — Ajout réel dans Radarr et Sonarr

Sur l'installation de test, avec l'accord du propriétaire : ajouter un film et une série
avec les corps décrits dans [06-connecteurs.md](06-connecteurs.md), sans lancer la
recherche de téléchargement, contrôler le résultat (profil, dossier, première saison
seule surveillée, type `anime`), puis supprimer les deux. Les réponses sont enregistrées
pour les faux services.

### Essai n° 4 — Liaison entre le téléphone et le serveur

Une application Expo minimale et un serveur minimal. Questions :

1. Un iPhone et un Android réels joignent-ils le serveur en HTTP simple, sur le Wi-Fi
   puis par Tailscale ? Quelles déclarations l'application doit-elle faire (exception au
   blocage du HTTP, accès au réseau local) ?
2. Le `fetch` d'Expo lit-il un flux d'événements au fil de l'eau, sur les deux systèmes,
   avec un `POST` et un en-tête d'autorisation ?
3. Que devient le flux quand l'application passe en arrière-plan puis revient ?
4. Le jeton survit-il à un redémarrage du téléphone dans le coffre du système ?

Si la réponse à 2 est non, le flux passe par une bibliothèque dédiée ou par WebSocket ;
le reste de l'API ne change pas.

## 2. Étapes

### Étape 1 — Socle

Contenu : dépôt ; serveur Rust avec la couche d'accès aux données pour SQLite,
PostgreSQL et MySQL, migrations, appairage, appareils, réglages chiffrés, description
OpenAPI et types générés pour l'application, connexions TMDB, Radarr, Sonarr et Jellyfin avec leur test ; application avec
appairage, assistant de connexion, écran des réglages, écran « Serveur » (état et
options), français et anglais ; image
Docker ; intégration continue ; versions de développement de l'application sur un iPhone
et un Android.

Terminé quand :

- un téléphone s'appaire avec un code, un second aussi, et un appareil retiré est
  refusé aussitôt ;
- une installation neuve se règle entièrement depuis le téléphone ;
- chaque connexion se teste et affiche la version du service ou une erreur claire ;
- les secrets sont chiffrés en base et jamais rendus par l'API ;
- les mêmes tests passent sur SQLite, PostgreSQL et MySQL ;
- le serveur de développement et tous les tests tournent sans aucun compte tiers.

### Étape 2 — Parcours à la main

Contenu : recherche TMDB, reconnaissance des animes, état en bibliothèque, détail d'un
titre, ajout avec confirmation (première saison, profil par défaut, contrôle de l'espace
libre), journal des ajouts.

Terminé quand :

- on cherche un film et une série, on voit leur état, on les ajoute, et l'état passe à
  « attendu » puis « en cours » ;
- un titre déjà présent n'a pas de bouton d'ajout ;
- l'ajout est refusé sous le seuil d'espace libre ;
- un double appui n'ajoute qu'une fois ;
- hors de portée du serveur, l'application le dit au lieu de tourner dans le vide.

### Étape 3 — Agent avec Claude

Contenu : connexion du fournisseur (abonnement ou clé), discussions, outils
`search_titles`, `get_title`, `check_library`, `propose_titles`, flux au fil de l'eau,
cartes de proposition, confirmation, plafond du jour, purge.

Terminé quand :

- les scénarios 1, 2, 5, 6, 7 et 9 de [03-agent.md](03-agent.md) donnent un résultat
  correct avec un vrai fournisseur ;
- les tests de sécurité 1 à 5 et 9 de [07-securite.md](07-securite.md) passent ;
- une discussion se poursuit sur plusieurs messages et se retrouve après un redémarrage
  du serveur comme de l'application ;
- une réponse commencée avant un passage en arrière-plan est complète au retour.

### Étape 4 — Bibliothèque, fiches et goûts

Contenu : import Jellyfin, liste de la bibliothèque (titres de Radarr et de Sonarr, avec
leur statut de visionnage), onglet « Bibliothèque » et son filtre « Vus ailleurs », note
et avis, profil de goûts, outils `get_taste_profile` et `get_watch_history`, page d'un
titre avec ses images, sa bande-annonce et sa distribution.

Révisé le 2026-12-03 : l'onglet s'appelait « Fiches » et ne listait que les titres vus.
L'écran « ce que l'agent sait de moi » est retiré.

Terminé quand :

- l'onglet liste les titres de Radarr et de Sonarr, vus ou non ;
- un titre noté puis retiré de la bibliothèque reste visible sous « Vus ailleurs », avec
  sa note ;
- l'import crée les fiches attendues et ne touche à aucune note ;
- les scénarios 3, 4 et 8 donnent un résultat correct ;
- un titre vu n'est plus proposé, sauf demande explicite.

### Étape 5 — OpenAI

Contenu : second fournisseur, selon le résultat de l'essai n° 2 ; choix du fournisseur
par défaut et par discussion.

Terminé quand : les scénarios de l'étape 3 passent avec OpenAI, et une discussion
commencée avec un fournisseur ne casse pas si l'on change le fournisseur par défaut.

Fait : pilote de Codex, modèles, connexion par code, tests avec un faux programme ;
écrans Modèles, Claude et OpenAI, choix du modèle à la première question d'une
discussion ; huit tours avec un vrai compte ; Claude Code et Codex dans l'image, lancés
sous un second utilisateur ([10-essais.md](10-essais.md)). Reste : un tour avec Claude
Code dans l'image, et les scénarios sur un catalogue réel.

### Étape 6 — Recherche dans les avis

Contenu : option RAG définie sur le serveur, connexion Voyage AI ou Mistral, indexation,
réindexation, outil `search_reviews`, affichage de l'option dans l'écran « Serveur ».

Terminé quand : une demande comme « un film dans le ton de ce que j'ai écrit sur
*Arrival* » retrouve l'avis ; changer de fournisseur réindexe tout ; RAG désactivé,
l'outil n'est pas déclaré et l'application l'indique ; activé sans clé, le serveur
refuse de démarrer.

Fait : vecteurs en base, mise à jour à chaque avis écrit, réindexation, outil
`search_reviews`, état de l'option ; dans l'application, le nombre d'avis indexés,
l'erreur et le bouton « Réindexer » ; essai réussi avec Voyage AI et Claude Haiku
([10-essais.md](10-essais.md)). Reste : Mistral avec une vraie clé.

### Étape 7 — Publication

Contenu : README en anglais, mention TMDB, `SECURITY.md`, image multi-architecture,
relecture des règles d'Anthropic et d'OpenAI, dépôt public ; puis comptes développeur,
fiches des magasins, serveur de démonstration, envoi en validation.

Terminé quand : une personne extérieure installe le serveur et l'application en suivant
le README seul.

Fait : README, `SECURITY.md`, `CONTRIBUTING.md`, logo TMDB dans « À propos », relecture
des règles d'Anthropic et d'OpenAI, publication de l'image écrite mais pas lancée. Le
dépôt est déjà public. L'image publiée ne contient pas Claude Code : `install-claude`
le télécharge chez Anthropic. La version `v0.1.0` est étiquetée, son image publiée et
installée ; la `v0.2.0` l'a remplacée, avec l'application construite par EAS : fichier
Android joint à la version sur le dépôt, envoi à TestFlight pour iOS
([10-essais.md](10-essais.md)). Reste : les magasins (fiches, serveur de démonstration,
envoi en validation) ; et faire suivre le README par une personne extérieure.

Jusqu'à cette étape, l'application s'installe par TestFlight et par la piste de test
interne de Google : pas besoin d'attendre les magasins pour s'en servir.

### Ensuite

OpenRouter, notifications, verrouillage par empreinte ou visage, plusieurs personnes par
installation.

## 3. Dépendances entre étapes

```
essais 1, 2, 3, 4
      │
      ▼
   étape 1 ──► étape 2 ──► étape 3 ──► étape 4 ──► étape 6
                              │
                              └──────► étape 5
                                                 toutes ──► étape 7
```

L'étape 2 est utile seule : Askarr sert déjà de recherche avec ajout, sans modèle.

## 4. Risques

| Risque | Effet | Parade |
|---|---|---|
| Le mode abonnement ne tient pas dans un conteneur, ou n'est pas permis | Pas d'accès par forfait | L'interface commune des fournisseurs permet une boucle par clé d'API ; l'essai n° 1 tranche avant tout développement |
| Les règles des fournisseurs changent | Le mode abonnement doit être retiré | Mode clé d'API toujours présent ; relecture avant publication |
| Codex garde un terminal utilisable | Surface d'attaque | Essai n° 2 ; sinon OpenAI par clé d'API seulement |
| Piloter Claude Code en ligne de commande est moins confortable que par la bibliothèque TypeScript d'Anthropic (événements à lire soi-même, format qui peut changer) | Plus de code côté agent, régressions possibles | Essai n° 1 ; version de Claude Code figée par image ; événements enregistrés rejoués dans les tests |
| Trois bases à faire vivre | Un défaut propre à une base passe inaperçu | Tests sur les trois en intégration continue ; schéma limité au commun ; SQLite reste le cas conseillé |
| Un magasin refuse l'application (HTTP simple, lien avec le téléchargement, démonstration impossible) | Pas de publication publique | Serveur de démonstration ; fiche qui décrit un client pour son propre serveur ; à défaut, TestFlight et fichier Android sur le dépôt |
| Le flux au fil de l'eau ne passe pas sur un des deux systèmes | Réponse affichée d'un bloc | Essai n° 4 ; repli sur WebSocket |
| Application et serveur de versions différentes | Erreurs incompréhensibles | `minAppVersion`, écran dédié, compatibilité de 6 mois |
| Une mise à jour de Claude Code ou de Codex change leur comportement | Régression de l'agent | Versions figées par image ; scénarios rejoués avant chaque montée de version |
| Les propositions ignorent les goûts ou la demande | Produit décevant | Scénarios de réglage dès l'étape 3 ; profil de goûts visible par l'utilisateur |
| Radarr ou Sonarr changent leur API | Ajout cassé | Connecteurs étroits, tests de contrat, version du service affichée au test de connexion |
| Peu de fiches notées | Goûts mal cernés | L'agent fonctionne sans fiche ; l'application invite à noter après l'import |
| Le disque de 500 Go se remplit | Téléchargements bloqués | Seuil d'espace libre ; première saison seulement |

## 5. Points restants

À trancher par le porteur du projet, sans urgence :

1. **Seuil d'espace libre** : 50 Go proposés.
2. **Plafond de messages par jour** : 50 proposés.
3. **Durée de validité d'une proposition** : 7 jours proposés.
4. **Fréquence de l'import Jellyfin** : 6 heures proposées.
5. **Profil de qualité par défaut** sur l'installation de test, parmi les 6 existants.
6. **Films commencés mais non terminés** : aucune fiche créée dans cette conception.
7. **Port par défaut du serveur** : 5056 proposé (Seerr occupe 5055).
8. **Retrait d'office d'un appareil inactif** : 180 jours proposés.
9. **Autres options d'installation** : seuls le RAG et la base de données sont définis
   sur le serveur. Les adresses et les clés des services restent des réglages de
   l'application.
10. **MySQL** : des trois bases, c'est celle qui coûte le plus à tenir. Elle peut être
    retirée si personne ne s'en sert.

Tranché depuis : distribution par TestFlight et piste de test Google pour le moment,
publication sur les magasins plus tard.

À confirmer par un essai ou une étape, repris des mentions **[À vérifier]** :

| Point | Où |
|---|---|
| Dossier de connexion de Codex (`CODEX_HOME`) | Essai n° 2 |
| Mode clé d'API de Claude Code | Reste de l'essai n° 1 |
| Emplacement et suppression des sessions de Codex | Essai n° 2 |
| Retrait du terminal de Codex ; moyen de lui donner des outils | Essai n° 2 |
| Jeton d'appareil après un redémarrage complet du téléphone | Reste de l'essai n° 4 |
| Identifiants et épisodes vus d'une série dans Jellyfin | Étape 4 |
