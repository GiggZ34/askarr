# Askarr — conception

Conception d'Askarr, arrêtée le 2026-12-02 avant tout développement, puis tenue à jour
avec le code. L'installation et l'usage sont décrits en anglais dans le
[README](../../README.md) du dépôt.

**Askarr en une phrase** : on écrit « trouve-moi un anime de SF court, dans l'esprit de
Cowboy Bebop » ; un agent IA propose au plus 5 titres qui collent à la demande et à ses
goûts, puis les ajoute dans Radarr ou Sonarr une fois confirmés. Le téléchargement et la
lecture restent l'affaire de la pile existante (client torrent, Jellyfin).

## Documents

| Document | Contenu |
|---|---|
| [01-produit.md](01-produit.md) | Périmètre, parcours, écrans, règles de fonctionnement |
| [02-architecture.md](02-architecture.md) | Composants, flux d'une demande, choix techniques, structure du dépôt |
| [03-agent.md](03-agent.md) | Fournisseurs de modèle, outils, consignes, garde-fous de l'agent |
| [04-donnees.md](04-donnees.md) | Schéma de la base, secrets, conservation |
| [05-api.md](05-api.md) | API HTTP entre l'application et le serveur, flux d'événements |
| [06-connecteurs.md](06-connecteurs.md) | TMDB, Radarr, Sonarr, Jellyfin : appels vérifiés et correspondances |
| [07-securite.md](07-securite.md) | Menaces, accès, secrets, règles des fournisseurs sur les abonnements |
| [08-exploitation.md](08-exploitation.md) | Installation, configuration, sauvegarde, tests, intégration continue |
| [09-plan.md](09-plan.md) | Essais préalables, étapes de construction, risques, points restants |
| [10-essais.md](10-essais.md) | Résultats des essais déjà menés |

## Marquage

- **[Décidé]** — tranché par le porteur du projet.
- **[Proposé]** — choix de conception fait ici, à contester si besoin.
- **[Vérifié]** — contrôlé le 2026-12-02 sur l'installation de test ou dans la
  documentation de l'éditeur.
- **[À vérifier]** — non contrôlé ; à confirmer par un essai avant de s'appuyer dessus.

## Décisions

| Sujet | Décision |
|---|---|
| Recherche | **[Décidé]** L'agent cherche des titres qui correspondent à la demande et aux goûts. |
| Nombre de propositions | **[Décidé]** 5 au plus par réponse. |
| Autonomie | **[Décidé]** L'agent propose, l'utilisateur confirme. Aucun ajout sans confirmation. |
| Source de découverte | **[Décidé]** TMDB (une clé gratuite par installation). |
| Seerr | **[Décidé]** Contourné : Askarr parle directement à Radarr et Sonarr. Seerr peut continuer à tourner à côté. |
| Utilisateurs | **[Décidé]** Modèle « comme T3 Code » : une installation, un propriétaire. Tout se branche dans les paramètres. |
| Jellyfin | **[Décidé]** Le compte et l'adresse Jellyfin se connectent dans les paramètres, comme source de l'historique de visionnage. Ce n'est plus la porte d'entrée d'Askarr. |
| Fournisseurs de modèle | **[Décidé]** Claude et OpenAI, connectés et réglés dans les paramètres (modèle par défaut, etc.). OpenRouter reporté après la première version. |
| Accès au modèle | **[Décidé]** Par l'abonnement du propriétaire (Claude Code, Codex) comme le fait T3 Code, ou par clé d'API. |
| Serveur | **[Décidé]** Un seul serveur, entièrement en Rust. L'application mobile reste en TypeScript (Expo). |
| Surfaces | **[Décidé]** Une application iOS et Android, et un serveur chez le propriétaire. Pas de site web. |
| Fiches | **[Décidé]** Une fiche par film, série ou anime : note entière de 1 à 10 + avis. |
| Bibliothèque | **[Décidé]** L'onglet « Bibliothèque » liste les titres possédés (ceux de Radarr et de Sonarr), vus ou non. Un titre noté sans être possédé garde sa fiche, sous le filtre « Vus ailleurs ». |
| Titres déjà présents | **[Décidé]** Proposés avec la mention « déjà disponible », sans bouton d'ajout ; ils comptent dans les 5. Les titres déjà vus sont écartés sauf demande contraire. |
| Séries | **[Décidé]** À l'ajout, Sonarr surveille toujours la première saison seulement. |
| Profil de qualité | **[Décidé]** Un profil par défaut choisi dans les paramètres ; pas de choix à la confirmation. |
| Historique des discussions | **[Décidé]** Conservé ; purge après 90 jours d'inactivité, durée réglable. |
| Plafond | **[Décidé]** Nombre de messages par jour, réglable. |
| Langue de l'interface | **[Décidé]** Français et anglais dès le départ. |
| Conventions | **[Décidé]** Code, commentaires, commits et README public en anglais ; documents de conception en français. |
| RAG | **[Décidé]** Optionnel, désactivé par défaut. C'est une option du serveur, définie à son installation ; l'application en montre l'état. Activé, il exige une clé Voyage AI ou Mistral. |
| Réglages | **[Décidé]** Les réglages d'usage se font dans l'application. Les options d'installation se définissent sur le serveur, et l'application affiche l'état du serveur et les options disponibles. |
| Appairage | **[Décidé]** Un téléphone s'appaire par un code à usage unique ; un appareil se retire depuis un autre appareil. |
| Distribution de l'application | **[Décidé]** TestFlight (et piste de test Google) pour le moment ; les comptes développeur existent. Publication sur les magasins plus tard. |
| Coût et confidentialité | **[Décidé]** Accepté : les messages sont facturés ou décomptés par le fournisseur, et les avis lui sont envoyés. |
| Licence, nom | **[Décidé]** MIT, Askarr. |
| Base de données | **[Décidé]** Au choix de la personne qui installe : SQLite (par défaut), PostgreSQL ou MySQL/MariaDB. **[Proposé]** Une seule couche d'accès, SeaORM, pour les trois. |
| Protection de l'accès | **[Proposé]** Pas de mot de passe : seul un téléphone appairé accède au serveur. |

## Ce qui a changé depuis le compte rendu de départ

Le compte rendu du 2026-12-02 prévoyait un `core` en Rust, un `agent` en Python, des
clés d'API uniquement, PostgreSQL et la connexion par comptes Jellyfin. Pendant la séance
de conception, le porteur du projet a retenu le modèle de T3 Code :

1. **Abonnements.** L'agent pilote Claude Code et Codex, connectés sur le serveur par le
   propriétaire. Les clés d'API restent possibles.
2. **Un seul serveur, en Rust.** Il a d'abord été prévu en TypeScript, parce que la
   bibliothèque d'Anthropic qui pilote Claude Code est en TypeScript. Le porteur du
   projet préfère Rust, et c'est possible : Claude Code se pilote aussi en ligne de
   commande depuis n'importe quel langage, et Codex parle un protocole indépendant du
   langage. Python disparaît dans les deux cas.
3. **Un propriétaire, pas des comptes.** Un abonnement est personnel : les règles
   d'Anthropic interdisent de faire passer par lui les demandes d'autres personnes
   (voir [07-securite.md](07-securite.md)). Jellyfin devient une connexion des paramètres.
4. **Configuration dans l'application**, plus dans des variables d'environnement.
5. **Base au choix.** SQLite par défaut : un fichier, rien d'autre à installer.
   PostgreSQL ou MySQL pour qui préfère sa propre base. pgvector n'est plus nécessaire :
   les vecteurs du RAG sont rangés dans une colonne ordinaire.
6. **Application mobile à la place du site web.** Comme celle de T3 Code, elle pilote le
   serveur ; elle ne le remplace pas. Claude Code et Codex ne peuvent pas tourner dans un
   téléphone : sans serveur, seul l'accès par clé d'API resterait possible. Le porteur du
   projet a choisi de garder le serveur pour garder l'abonnement.

Réponses données avant ce changement et devenues sans objet : « tout compte Jellyfin
actif peut discuter et ajouter » (il n'y a plus qu'un propriétaire) et le plafond « par
utilisateur » (il devient un plafond de l'installation).

## Garde-fou central

Le modèle ne dispose d'aucun outil qui écrit dans Radarr ou Sonarr. Il enregistre des
propositions ; seul un appui de l'utilisateur déclenche un ajout. Une erreur du modèle, ou
un texte piégé lu dans un résumé TMDB ou un avis, ne peut donc pas ajouter un titre.
