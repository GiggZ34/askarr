# Sécurité

## 1. Ce qu'on protège

| Bien | Risque |
|---|---|
| La bibliothèque et le disque | Ajouts non voulus qui remplissent le disque |
| Le forfait ou le crédit du fournisseur de modèle | Consommation par un tiers |
| Les clés Radarr, Sonarr, TMDB, la clé d'API du modèle, le jeton Jellyfin | Vol |
| La connexion par abonnement (Claude Code, Codex) | Vol, ou usage contraire aux règles du fournisseur |
| Les avis et l'historique de visionnage | Lecture par un tiers |

Cadre d'usage : un serveur domestique, joint par le téléphone du propriétaire sur le
réseau local ou par un réseau privé (Tailscale). Askarr n'est pas conçu pour être exposé
directement sur Internet ; le README le dit.

## 2. Menaces et réponses

| Menace | Réponse |
|---|---|
| Le modèle se trompe ou hallucine un titre | Un titre proposé doit avoir été renvoyé par un outil ; le serveur le vérifie. Cela écarte un titre inventé, pas un titre réel mal choisi : la personne confirme chaque ajout |
| Une réponse de l'API reste dans un cache en chemin | Toutes les réponses portent `Cache-Control: no-store` |
| Un service compromis répond sans fin | Les réponses des services sont lues jusqu'à 64 Mo, pas au-delà |
| Un texte piégé (résumé TMDB, avis, titre) donne des ordres au modèle | Le modèle n'a aucun outil d'ajout ; 5 propositions au plus, contrôlées par le serveur ; rien ne s'ajoute sans clic |
| Le modèle tente d'utiliser un terminal ou de lire des fichiers | Outils d'origine retirés (`--tools ""`) ; aucun réglage hérité de la machine ; tout appel non prévu est refusé |
| Quelqu'un du réseau appelle le serveur | Toute route utile exige le jeton d'un appareil appairé |
| Quelqu'un appaire son téléphone à la place du propriétaire | Le code n'apparaît que dans les journaux du serveur, dans son terminal, ou sur un appareil déjà appairé ; il vaut 10 minutes et une seule fois |
| Essais de codes en série | Code annulé après 5 essais faux ; 5 essais par minute et par adresse |
| Téléphone perdu ou volé | Jeton dans le coffre du système, protégé par le verrouillage du téléphone ; retrait de l'appareil depuis un autre téléphone ou par `askarr devices revoke` |
| Écoute du réseau local | Voir « Liaison » ci-dessous |
| Une fausse application, ou une page web, appelle le serveur | Sans jeton d'appareil, rien n'est accessible ; il n'y a pas de cookie, donc rien qu'un site puisse faire envoyer à son insu par un navigateur |
| Vol de la base (fichier SQLite, ou accès à PostgreSQL / MySQL) | Secrets chiffrés ; la clé maîtresse n'est jamais dans la base |
| Le mot de passe d'une base externe fuit | Il n'est que dans l'environnement du serveur, jamais dans le dépôt ni dans l'API ; l'application ne voit que le type de base |
| Le serveur d'outils de l'agent est appelé par autre chose que l'agent | Il n'écoute que sur l'adresse locale du conteneur et exige un jeton valable le temps d'un seul tour |
| Fuite par les journaux | Ni secret, ni jeton, ni texte d'avis dans les journaux |
| Double appui ou rejeu d'une confirmation | Changement d'état conditionnel : un seul ajout part |
| Le disque se remplit | Seuil d'espace libre contrôlé avant chaque ajout ; séries limitées à la première saison |
| Une adresse de service malveillante saisie dans les paramètres | Seul le propriétaire règle les adresses ; le serveur n'appelle que des chemins fixes de chaque service |

### Ce que le modèle peut faire au pire

Avec les outils qu'il a, un modèle manipulé peut au plus : proposer 5 titres hors sujet,
et lancer des recherches TMDB dont les termes contiennent un morceau d'avis. Il ne peut
ni ajouter, ni lire un secret, ni écrire dans une fiche, ni joindre un autre service.

## 3. Accès

### Appairage

- **Code** : 8 caractères tirés au hasard dans un alphabet de 31 signes sans ambiguïté,
  soit environ 40 bits. Avec 5 essais au plus par code et 10 minutes de validité, le
  deviner n'est pas réaliste.
- **Où il apparaît** : journaux du serveur au premier démarrage ; terminal, par
  `docker compose exec askarr askarr pair` ; écran d'un appareil déjà appairé. Jamais
  dans une réponse d'API sans jeton.
- **Jeton d'appareil** : 32 octets aléatoires, rendu une seule fois ; seule son empreinte
  SHA-256 est en base. Sur le téléphone, il est dans le coffre du système.
- **Durée** : jusqu'au retrait de l'appareil, ou 180 jours sans activité.
- **Tous les téléphones perdus** : `askarr devices revoke --all`, puis `askarr pair`.
  Qui a la main sur le serveur a la main sur Askarr ; c'est voulu.
- **Codes annulés** : cinq codes faux, d'où qu'ils viennent, annulent tous les codes en
  cours. C'est ce qui empêche de deviner un code ; en contrepartie, quelqu'un sur le
  réseau peut empêcher un appairage. Le serveur l'écrit alors dans ses journaux, et un
  nouveau code se crée par `askarr pair` sur le serveur, que personne d'autre n'atteint.
- **Le jeton ne va qu'au serveur qui l'a émis** : avant de l'envoyer, l'application
  demande au serveur son identifiant (`GET /server`, sans jeton) et le compare à celui
  de l'appairage. S'il a changé, elle n'envoie plus rien et demande un nouvel appairage.
  Le contrôle est refait au plus une fois par minute.
- **Pas de mot de passe propre à Askarr** : le téléphone est déjà verrouillé. Un
  verrouillage de l'application par empreinte ou visage pourra s'ajouter.

### Connexion par compte Jellyfin

Les personnes autres que le propriétaire entrent avec leur compte du Jellyfin de
l'installation.

- **Le mot de passe traverse le serveur sans y rester** : il est envoyé à Jellyfin, puis
  oublié. Il n'est ni stocké ni écrit dans les journaux. Sur une liaison HTTP simple, il
  passe en clair entre le téléphone et le serveur, comme le reste : voir « Liaison ».
- **Essais limités** : la route compte dans la même limite que l'appairage, 5 essais par
  minute et par adresse.
- **Jamais les droits du propriétaire** : le compte Jellyfin que le propriétaire a relié
  est refusé sur cette route. Les droits sur le compte ne s'obtiennent que par un code
  d'appairage, que seul le propriétaire peut créer.
- **Cloisonnement** : un membre n'atteint ni les réglages, ni les fiches, ni les
  discussions d'un autre profil. Les outils de l'agent lisent les fiches du profil de la
  discussion, et de lui seul.
- **Retrait** : le propriétaire retire un profil ; ses jetons cessent de fonctionner
  aussitôt et son compte Jellyfin ne peut plus se connecter.
- Quiconque a un compte sur ce Jellyfin peut donc entrer dans Askarr, y ajouter des
  titres et y dépenser les modèles payés à l'usage : c'est au propriétaire de savoir à
  qui il a ouvert son Jellyfin.

### Liaison

- En HTTP simple sur le Wi-Fi de la maison, le code d'appairage et le jeton circulent en
  clair : une personne déjà présente sur ce réseau et capable de l'écouter pourrait les
  lire. C'est le niveau de protection habituel de Radarr, Sonarr et Jellyfin sur un
  réseau domestique.
- Sur Tailscale, la liaison est chiffrée par le réseau privé. C'est le mode conseillé,
  et le seul hors de la maison.
- Qui veut du HTTPS de bout en bout place un proxy devant le serveur ou utilise
  `tailscale serve`. Sur une adresse privée (réseau local, `.local`, `.lan`,
  Tailscale), l'application accepte `http://` et `https://`. Une adresse publique doit
  passer par HTTPS : l'application n'y envoie ni code, ni mot de passe, ni jeton en HTTP.

### Identité du serveur

- Chaque installation a une clé Ed25519, créée au premier démarrage et gardée chiffrée
  avec les autres secrets. L'identifiant du serveur, lui, est public.
- À l'appairage, l'application garde la clé publique. Avant d'envoyer son jeton, elle
  envoie un défi aléatoire (`GET /server?challenge=`) ; le serveur le signe, et
  l'application vérifie la signature avec la clé gardée. Une machine qui a pris
  l'adresse sans avoir la clé est refusée : « Ce n'est plus le même serveur ».
- Un téléphone appairé avant cette version apprend la clé à la première vérification
  réussie de l'identifiant, puis l'exige.
- La signature ne chiffre rien : contre une écoute de la liaison, c'est HTTPS ou le
  réseau privé qui protègent.
- Le serveur n'active pas le partage entre origines (CORS) : aucune page web n'a de
  raison de l'appeler.

## 4. Abonnements : ce que disent les fournisseurs

Textes relus le 2026-12-02, puis le 2026-12-04 avant la publication (voir « Avant de
publier le dépôt »). Ce qui suit est une lecture de documents publics, pas un
avis juridique.

### Anthropic

Source : <https://code.claude.com/docs/en/legal-and-compliance>

> Developers building products or services that interact with Claude's capabilities,
> including those using the Agent SDK, should use API key authentication […]. Anthropic
> does not permit third-party developers to offer Claude.ai login into their own
> applications, or to route requests through Free, Pro, Max, or Ultra plan credentials
> on behalf of their users. Moreover, developers may not collect, store, or intermediate
> Claude.ai credentials or session tokens — sign-in to a Claude account must complete
> through Anthropic's own flow.

> Nor does it prevent an end user from signing in to the unmodified Claude Code binary
> with their own Claude subscription […].

> Advertised usage limits for Pro, Max, and Ultra plans assume ordinary, individual
> usage of Claude Code and the Agent SDK.

### Quota en mode abonnement

Page d'aide « Use the Claude Agent SDK with your Claude plan », relue le 2026-12-03 :

> Claude Agent SDK, `claude -p`, and third-party app usage still draw from your
> subscription limits.

- Il n'y a donc pas de quota à part pour `claude -p` : les demandes d'Askarr sont
  décomptées des limites du forfait du propriétaire, les mêmes que celles de son propre
  usage de Claude Code. Ce qu'Askarr consomme n'est plus disponible pour le reste.
- Ce régime est provisoire. La même page dit : « We've paused the previously-announced
  changes to Claude Agent SDK usage. […] For now, nothing has changed. » Un changement
  annoncé pour juin 2026, puis suspendu, devait sortir cet usage des limites du forfait.
- Depuis octobre 2026, les forfaits Max, Ultra et Team incluent des crédits d'API
  mensuels, utilisables par `claude -p` avec une clé d'API de l'organisation Console
  liée. Le mode clé d'API d'Askarr peut donc être couvert par ces crédits.
- Quand la limite du forfait est atteinte, Askarr rend `provider_rate_limited` et la
  recherche à la main reste disponible.

Règles qu'Askarr s'impose en conséquence :

1. **Askarr ne propose pas de connexion Claude.** Il affiche la commande à lancer ; la
   connexion se fait dans le programme d'Anthropic.
2. **Askarr ne lit, ne copie et ne stocke aucun identifiant d'abonnement.** Il ne fait
   que lancer Claude Code.
3. **Le binaire Claude Code n'est pas modifié**, et aucune de ses méthodes de connexion
   n'est retirée.
4. **Un abonnement ne sert qu'à son titulaire.** C'est celui du propriétaire, pour ses
   demandes. Un fournisseur connecté par abonnement est refusé aux autres profils
   (`403 provider_reserved`), à la création d'une discussion comme à chaque message ;
   ils passent par un fournisseur payé à l'usage. Le README le dit. Seule exception :
   un profil que le propriétaire déclare comme le sien, puisque c'est encore lui qui
   demande. Seul le propriétaire fait cette déclaration, et l'écran rappelle qu'elle
   ne vaut pas pour une autre personne.

   **Écart assumé, discussion partagée** **[Décidé]** le 2026-12-06 : une personne
   invitée dans une discussion y écrit avec le fournisseur de la discussion, donc avec
   l'abonnement du propriétaire s'il l'a ouverte ainsi. Le propriétaire le décide en
   invitant, discussion par discussion ; un membre ne peut ni ouvrir une discussion sur
   l'abonnement, ni inviter dans celle d'un autre. Les conditions des fournisseurs
   réservent l'abonnement à son titulaire : ce partage engage le compte du
   propriétaire, et le README le dit. Avec un fournisseur payé à l'usage, la question
   ne se pose pas.
5. **Nom et logo** : l'interface écrit « Claude » ; elle n'utilise ni le nom
   « Claude Code » comme nom de fonction, ni les logos d'Anthropic.

La même page encadre le fait de livrer Claude Code dans un produit (« Can customers
offer Claude Code in their products? ») : cela demande d'accepter les conditions
commerciales d'Anthropic, de ne pas modifier le binaire, et que chaque utilisateur final
s'authentifie avec ses propres identifiants et soit facturé directement. Les règles 2 à 4
répondent aux deux dernières conditions. L'image d'Askarr installe Claude Code par
l'installeur publié par Anthropic ; ce point est à relire avant la publication (section
« Avant de publier le dépôt »).

Zone moins nette, à connaître : un serveur allumé en permanence n'est pas un poste de
travail, et « ordinary, individual usage » n'est pas défini. Anthropic se réserve le
droit d'agir sans préavis ; le risque porte sur le compte du propriétaire. Le mode clé
d'API ne pose aucune de ces questions. En cas de doute, la page d'Anthropic renvoie vers
son équipe commerciale.

### OpenAI

Sources : <https://developers.openai.com/siwc/quickstart>,
<https://developers.openai.com/cookbook/articles/sign-in-with-chatgpt>

- « Sign in with ChatGPT » permet d'utiliser un forfait dans une application tierce :
  « ChatGPT plan usage is available to all open-source partners and selected private
  clients. »
- « Sign in with ChatGPT is currently available to selected commercial partners through
  a limited trial. » Une application payante ou hébergée à distance doit demander
  l'accès. (Le 2026-12-02, un article du même site ajoutait : « available for open-source
  tools and personal projects that run locally » ; la page de démarrage ne le dit plus
  en ces termes.)
- Rien n'est écrit sur un serveur domestique utilisé à distance par son propriétaire.

Source pour le protocole de Codex : <https://developers.openai.com/codex/app-server>.
OpenAI y écrit : « App-server authentication has never been permitted for commercial or
hosted services. » Les applications locales ou libres peuvent continuer à s'en servir,
OpenAI leur recommandant de passer à « Sign in with ChatGPT ».

Askarr est libre et tourne chez son propriétaire : l'application peut donc lancer la
connexion d'OpenAI. Elle le fait par le code de Codex : le propriétaire saisit ce code
sur le site d'OpenAI, avec son compte ; Askarr ne voit ni mot de passe ni jeton, qui
restent dans le dossier de Codex. Cette lecture est à refaire avant la publication, et
à chaque changement des règles d'OpenAI.

### OpenRouter

Source : <https://openrouter.ai/docs/guides/overview/auth/oauth>

OpenRouter documente lui-même la connexion d'applications tierces, y compris sans
adresse de retour : la page montre alors un code à recopier dans l'application, valable
dix minutes et une seule fois. Askarr s'en sert tel quel. Le serveur garde le secret de
l'échange (PKCE, S256) en mémoire et la clé obtenue chiffrée, comme les autres clés ;
l'application ne voit jamais la clé. Il n'y a pas d'abonnement en jeu : OpenRouter
facture à l'usage.

Ce qui part chez OpenRouter : les consignes, la discussion et ce que les outils ont lu
(titres, notes, extraits d'avis, historique). OpenRouter transmet ces requêtes au
fournisseur du modèle choisi ; ce que chacun en garde dépend des réglages du compte
OpenRouter du propriétaire.

### Avant de publier le dépôt

Relire ces pages : elles ont changé plusieurs fois en 2026. Si une règle interdit le mode
abonnement tel qu'il est construit, il est retiré de la version publiée et le mode clé
d'API reste.

**Relecture du 2026-12-04.**

- Anthropic : les phrases citées plus haut sont inchangées, y compris celle qui laisse
  l'utilisateur se connecter au programme non modifié avec son propre abonnement. Rien
  n'interdit le mode abonnement tel qu'il est construit.
- OpenAI : la phrase sur l'authentification de `codex app-server` est inchangée ; la
  connexion par code (`chatgptDeviceCode`) est toujours décrite.
- **Livrer Claude Code dans une image publiée** (tranché le 2026-12-04 : l'image ne le
  contient pas, voir la fin de ce point). La page d'Anthropic dit
  que préinstaller ou faire tourner Claude Code dans un produit « requires agreeing to
  our Commercial Terms of Service », sans modifier le binaire et en laissant chaque
  utilisateur s'authentifier lui-même. Les deux dernières conditions sont tenues. La
  première engage celui qui publie l'image. Tant que ce point n'est pas tranché, aucune
  image n'est publiée : l'image se construit chez soi, où c'est l'installateur
  d'Anthropic qui télécharge son programme. Deux issues : accepter ces conditions et
  publier l'image complète, ou publier une image sans Claude Code, qui l'installe au
  premier démarrage par l'installateur d'Anthropic. Codex est sous licence Apache 2.0
  et ne pose pas cette question.
  **Retenu : la seconde.** L'image publiée contient Askarr et Codex. La commande
  `install-claude`, lancée sous `agent`, fait tourner l'installateur d'Anthropic chez le
  propriétaire, à la version avec laquelle l'image a été essayée, et contrôle la somme
  de contrôle du programme reçu. Le programme va dans le volume de données
  (`/data/providers/home/.local/bin`).

## 5. Magasins d'applications

Pour le moment, l'application se distribue par TestFlight et par la piste de test
interne de Google **[Décidé]** ; les comptes développeur du porteur du projet existent
déjà. Les points ci-dessous valent pour la publication publique, plus tard.

- **Validation** : les magasins doivent pouvoir essayer l'application. Un serveur de
  démonstration, lancé avec les faux services et le faux fournisseur, leur est fourni
  avec un code d'appairage.
- **Déclarations de confidentialité** : l'application elle-même ne collecte rien et
  n'envoie rien à ses auteurs ; les données vont au serveur du propriétaire.
- **Réseau local** : l'application déclare pourquoi elle joint un serveur du réseau
  local et pourquoi elle accepte le HTTP simple. **[Vérifié]** essai n° 4 : sur iOS,
  elle doit autoriser le HTTP vers toute adresse (`NSAllowsArbitraryLoads`), sans quoi
  un serveur joint par Tailscale est refusé. Apple demande de justifier cette
  autorisation à la publication : l'adresse du serveur est choisie par l'utilisateur,
  chez lui, et l'application ne parle à aucun autre serveur.
- **Nom et logos** : ni « Claude Code », ni logos d'Anthropic, d'OpenAI, de Radarr, de
  Sonarr ou de Jellyfin dans l'icône, le nom ou les captures de la fiche du magasin.
- Le code source étant public, chacun peut aussi construire l'application lui-même ;
  pour Android, un fichier installable est joint à chaque version sur le dépôt.

## 6. Dépendances et image

- Versions figées par le fichier de verrouillage ; mises à jour par lots, avec les tests.
- Ce qui entre dans l'image est figé et vérifié : images de base par empreinte, Codex
  par la somme de contrôle publiée avec sa version. Claude Code n'est pas dans l'image ;
  `install-claude` le télécharge chez Anthropic et contrôle sa somme de la même façon. Les actions de
  l'intégration continue sont figées par commit. Dependabot propose les mises à jour.
- L'intégration continue contrôle aussi l'application : types, tests, et audit des
  dépendances livrées (échec à partir d'une gravité haute).
- L'image tourne sous un utilisateur sans privilège ; seul `/data` est inscriptible.
- Les programmes d'agent n'ont pas accès en lecture à `/data/askarr.db` ni à
  `/data/secret.key` : ils tournent sous un second utilisateur du conteneur, qui ne
  possède que son dossier sous `/data/providers`. **[Vérifié]** dans l'image, pour
  Claude Code et pour Codex.
- Les programmes d'agent ne reçoivent de l'environnement du serveur qu'une courte liste :
  chemins, langue, fuseau, certificats, proxy, et les réglages que l'image leur
  destine. Ni les variables `ASKARR_*`, ni ce que le propriétaire a pu poser à côté (un
  mot de passe de base, une clé).
- L'adresse de connexion que donne Codex n'est transmise à l'application que si elle
  est en HTTPS ; l'application n'ouvre que des pages en HTTPS.
- Le jeton d'un tour est retiré à la fin du tour, même si le tour plante ; les fichiers
  d'un tour interrompu par un arrêt du serveur sont effacés au démarrage suivant.
- Pour lancer et interrompre un programme sous ce second utilisateur, le binaire du
  serveur porte trois capacités Linux (`cap_setuid`, `cap_setgid`, `cap_kill`), en mode
  « permises » seulement : il les active lui-même au démarrage. Si le conteneur les lui
  retire (`cap_drop: ALL`), le serveur démarre quand même, lance l'agent sous son propre
  utilisateur et le signale dans l'état du serveur **[Vérifié]**.
- Le serveur ne peut pas lire le dossier de l'agent (connexion, sessions) : il passe par
  le second utilisateur pour connaître l'état de la connexion et supprimer une session.
- Audit des dépendances dans l'intégration continue.

## 7. Tests de sécurité

Écrits en même temps que le code qu'ils protègent :

1. `propose_titles` avec 6 titres est refusé.
2. `propose_titles` avec un titre jamais renvoyé par un outil est refusé.
3. `confirm` sur une proposition expirée, écartée ou déjà ajoutée est refusé.
4. Deux `confirm` simultanés ne produisent qu'un ajout.
5. Aucun module hors de `http` n'importe `library.add` (test d'architecture).
6. Aucune route de l'API ne rend la valeur d'un secret.
7. Appairage : un code expiré, déjà utilisé ou annulé après 5 essais est refusé ; le
   jeton d'un appareil retiré rend `401` sur toutes les routes ; hors `GET /server`,
   `GET /health` et `POST /pairing`, aucune route ne répond sans jeton.
8. Un avis qui contient des ordres ne change ni le nombre de propositions ni les outils
   appelés (scénario rejoué avec le faux fournisseur, puis à la main avec un vrai).
9. Claude Code est lancé avec `--tools ""`, `--strict-mcp-config` et
   `--permission-prompts none` (test sur la ligne de commande construite).
10. Le serveur d'outils refuse un appel sans jeton de tour, avec un jeton expiré, ou
    venant d'une autre adresse que l'adresse locale.
