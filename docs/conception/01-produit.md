# Produit

## 1. Pour qui, pour quoi

Askarr s'adresse à une personne qui héberge déjà Radarr, Sonarr et Jellyfin et qui veut
demander un film ou une série en langage naturel, depuis son téléphone, avec des
propositions qui tiennent compte de ce qu'elle a vu et aimé.

Askarr se compose de deux parties :

- **une application iOS et Android**, seule interface ;
- **un serveur**, installé chez le propriétaire à côté de ses autres services.

Une installation a **un propriétaire**. Il branche ses services et son fournisseur de
modèle dans les réglages de l'application, comme dans T3 Code.

Pourquoi un serveur : Claude Code et Codex, qui donnent accès au modèle par abonnement,
sont des programmes d'ordinateur. Ils ne peuvent pas tourner dans un téléphone.

## 2. Périmètre

Dans le périmètre :

- discuter avec un agent qui cherche sur TMDB et propose au plus 5 titres ;
- voir pour chaque titre s'il est absent, déjà disponible ou en cours de téléchargement ;
- ajouter un titre dans Radarr ou Sonarr après confirmation ;
- chercher et ajouter un titre à la main, sans l'agent ;
- parcourir sa bibliothèque, c'est-à-dire les titres présents dans Radarr et Sonarr ;
- tenir une fiche par titre : note sur 10 et avis ;
- importer l'historique de visionnage depuis Jellyfin ;
- une recherche sémantique dans ses avis, optionnelle (RAG).

Hors périmètre :

- Askarr ne configure aucun indexeur et ne télécharge rien : il s'arrête à l'ajout dans
  Radarr et Sonarr ;
- pas de gestion fine de Sonarr ou Radarr (saisons suivantes, suppression, changement de
  profil) : cela se fait dans leurs propres interfaces ;
- pas de lecture vidéo ;
- pas de site web ;
- pas de fonctionnement sans serveur ;
- pas de comptes multiples ni de partage entre personnes dans la première version ;
- pas d'OpenRouter dans la première version ;
- pas de notifications dans la première version.

## 3. Parcours

### 3.1 Premier lancement

1. Le propriétaire démarre le serveur. Ses journaux affichent un **code d'appairage** à
   usage unique.
2. Dans l'application, il saisit l'adresse du serveur et ce code. Le téléphone est
   appairé : il reçoit un jeton qu'il range dans le coffre du système.
3. Un assistant enchaîne les connexions, chacune avec un bouton « Tester » :
   TMDB, Radarr (profil de qualité et dossier par défaut), Sonarr (idem, avec réglages
   optionnels pour les animes), Jellyfin, puis un fournisseur de modèle.
4. Chaque étape peut être passée. Tant qu'une connexion manque, la fonction qui en dépend
   est grisée avec un raccourci vers le réglage manquant.

Un second téléphone ou une tablette s'appaire de la même façon, avec un nouveau code.

### 3.2 Demander avec l'agent

1. L'utilisateur écrit sa demande.
2. La réponse s'affiche au fil de l'eau. Pendant que l'agent travaille, une ligne dit ce
   qu'il fait (« recherche sur TMDB », « vérification dans la bibliothèque »).
3. L'agent rend au plus 5 cartes. Chaque carte porte l'affiche, le titre, l'année, le
   type, la durée ou le nombre d'épisodes, la note TMDB, une justification d'une ou deux
   phrases liée à la demande et aux goûts, et un état :
   - **absent** : bouton « Ajouter » ;
   - **déjà disponible** : mention, sans bouton ;
   - **en cours de téléchargement** ou **attendu** : mention, sans bouton. La mention
     dit où en est le titre : recherche en cours, aucune version retenue, en file,
     téléchargement, bloqué, en pause, rangement en cours, à vérifier. La fiche du
     titre ajoute la vitesse, le temps restant et les sources quand qBittorrent est
     réglé.
4. « Ajouter » ouvre une confirmation qui rappelle ce qui va se passer : service visé,
   profil de qualité, dossier, espace libre, et pour une série « première saison
   seulement ». L'utilisateur confirme.
5. La carte passe à « Ajouté ». Une erreur s'affiche sur la carte, avec un bouton
   « Réessayer ».
6. L'utilisateur peut affiner (« plus récent », « pas d'animation »). L'agent garde le
   fil de la discussion.

L'agent peut aussi répondre sans carte : pour poser une question quand la demande est
trop vague, ou pour dire qu'il n'a rien trouvé.

Si l'application passe en arrière-plan pendant une réponse, le serveur termine le tour.
Au retour, l'application recharge la discussion et affiche le résultat.

**À plusieurs.** Pour choisir quoi regarder avec quelqu'un du foyer, la personne le
mentionne dans son message : « Ce soir je regarde un film avec @Camille ». En tapant
« @ », l'application propose les autres profils.

- L'agent cherche alors ce qui convient à tous : il lit les notes, les goûts et ce que
  chacun a vu, propose de préférence ce qu'aucun n'a vu, et dit pourquoi le titre leur
  convient ensemble. Il ne reçoit le texte des avis de personne.
- La personne mentionnée reçoit une invitation, sur l'accueil de la discussion. Tant
  qu'elle n'a pas répondu, elle peut lire la discussion mais pas y écrire, et l'agent ne
  voit ni son historique ni ses notes. Une fois acceptée, la discussion entre dans son
  historique : elle ajoute les titres proposés et y écrit à son tour. Refusée, elle n'y a
  plus accès et n'y est pas réinvitée.
- Une ligne dans la discussion dit qui a été invité, puis sa réponse.
- La discussion reste celle de la personne qui l'a ouverte : elle seule invite, cinq
  personnes au plus, et elle seule la supprime.
- La discussion garde son fournisseur. Une personne invitée y écrit donc aussi quand
  ce fournisseur est l'abonnement du propriétaire : voir la section 3.7.
- Quand l'autre écrit, l'écran d'une discussion partagée se met à jour seul, en la
  relisant toutes les quelques secondes tant qu'elle est affichée. La réponse de l'agent
  à l'autre personne n'y arrive donc pas mot à mot.

### 3.3 Chercher à la main

Un champ de recherche interroge TMDB par le serveur. Les résultats portent les mêmes
états et le même bouton « Ajouter » avec la même confirmation. Ce parcours fonctionne
sans fournisseur de modèle.

### 3.4 Bibliothèque et fiches

- L'onglet « Bibliothèque » liste les titres possédés : ceux de Radarr et de Sonarr,
  qu'ils aient été vus ou non. Chaque titre porte son état (disponible, en cours,
  attendu), son statut de visionnage lu dans Jellyfin (vu, en cours, pas encore vu) et sa
  note s'il en a une.
- La liste se filtre par type, par statut de visionnage, et par « noté » ou « sans note ».
- La note et l'avis d'un titre forment sa **fiche**. Elle se remplit depuis la
  bibliothèque ou depuis le détail d'un titre.
- Le filtre « Vus ailleurs » montre les titres vus ou notés qui ne sont pas dans la
  bibliothèque : vus au cinéma, ou dont le fichier a été supprimé depuis. Leur fiche est
  gardée, pour que la note ne disparaisse pas avec le fichier et que l'agent continue
  d'en tenir compte.
- L'import Jellyfin crée des fiches sans note. Un bandeau propose de noter les derniers
  titres vus.
- Une fiche se crée aussi à la main, depuis la recherche.
- L'agent peut demander une note ou un avis quand cela l'aiderait ; il ne les enregistre
  pas lui-même.
- **Avis avec l'agent.** Sous le champ de l'avis, « Approfondir avec l'agent » ouvre un
  court échange. L'agent part de ce qui est déjà écrit, pose cinq questions au plus, sur le titre lui-même,
  puis propose un avis rédigé avec les mots de la personne. Elle l'enregistre, le
  modifie, ou demande un changement ; « Passer à l'avis » abrège les questions. Rien
  n'est enregistré sans son appui et la note reste choisie à la main. L'échange n'est
  pas gardé : seul l'avis l'est. Un avis plus riche aide l'agent à mieux proposer.
- **Dictée.** Les champs où l'on écrit son avis ou sa demande à l'agent ont un bouton
  micro : la reconnaissance vocale du téléphone écrit dans le champ. Rien ne part avant
  l'appui sur Envoyer ou Enregistrer.

### 3.5 Réglages

| Section | Réglages |
|---|---|
| Fournisseurs de modèle | Pour Claude et OpenAI : mode (abonnement ou clé d'API), état de la connexion, modèle par défaut, niveau d'effort. Choix du fournisseur par défaut. En mode abonnement, l'écran affiche la commande à lancer sur le serveur |
| TMDB | Clé, langue des résultats |
| Radarr | Adresse, clé, profil de qualité, dossier racine, seuil d'espace libre |
| Sonarr | Adresse, clé, profil, dossier racine ; profil et dossier optionnels pour les animes |
| Jellyfin | Adresse, compte ; fréquence de l'import ; bouton « Importer maintenant » |
| Général | Langue, plafond de messages par jour, durée de conservation des discussions |
| Appareils | Téléphones appairés ; retrait d'un appareil depuis un autre ; adresse du serveur |
| Consommation | Messages et jetons par jour |
| Serveur | État du serveur et options disponibles, en lecture seule (voir ci-dessous) |

Tous ces réglages sont enregistrés sur le serveur. Le téléphone ne garde que l'adresse
du serveur, son jeton et la langue de l'interface.

### 3.6 État du serveur et options

Deux sortes de réglages :

- **les réglages d'usage** se font dans l'application : tout le tableau ci-dessus ;
- **les options d'installation** se définissent sur le serveur, au moment de le
  déployer. L'application les montre sans pouvoir les changer.

Première option d'installation : la **recherche dans les avis (RAG)**. Elle s'active
sur le serveur, avec son fournisseur (Voyage AI ou Mistral) et sa clé.

L'écran « Serveur » affiche :

| Bloc | Contenu |
|---|---|
| Serveur | Version, depuis quand il tourne, version d'application minimale acceptée |
| Services | Pour TMDB, Radarr, Sonarr et Jellyfin : réglé ou non, joignable ou non, version, dernière vérification ; espace libre des dossiers ; date du dernier import Jellyfin |
| Fournisseurs de modèle | Pour Claude et OpenAI : installé, connecté, mode, modèle par défaut |
| Options | Recherche dans les avis : activée ou non, fournisseur, modèle, nombre d'avis indexés, erreur éventuelle ; bouton « Réindexer » |
| Limites | Messages utilisés aujourd'hui sur le plafond |

Une option désactivée sur le serveur apparaît comme « non activée sur ce serveur », avec
une phrase qui dit comment l'activer. L'application n'affiche que ce que le serveur
déclare : une option ajoutée plus tard apparaît sans mise à jour de l'application si elle
n'a pas besoin d'un écran propre.

### 3.7 Compte et profils

Une installation a **un compte** et **plusieurs profils**.

| | Compte | Profil |
|---|---|---|
| À qui | Au propriétaire de l'installation | À chaque personne |
| Contient | Connexions aux services, modèles, appareils, profils | Notes, avis, historique, discussions, ajouts faits |
| Qui le règle | Le propriétaire seul | Chacun le sien |

La bibliothèque est commune : ce que l'un ajoute, tous le voient, et le journal dit qui
l'a ajouté. Chacun ne voit que ses propres notes et ses propres discussions.

- **Le propriétaire** appaire son téléphone par code, comme avant. Tout téléphone
  appairé par code est à lui.
- **Les autres** se connectent avec leur compte du Jellyfin de l'installation : adresse
  du serveur, nom, mot de passe. Le profil se crée à la première connexion et prend le
  nom du compte ; ce que la personne a vu dans Jellyfin y arrive. Il faut donc que le
  propriétaire ait d'abord relié Jellyfin.
- Le propriétaire retire un profil : ses téléphones cessent de fonctionner et son compte
  Jellyfin ne peut plus se connecter. Ses notes sont gardées ; il peut être rétabli.
- **Modèles** : un abonnement Claude ou ChatGPT ne sert qu'à son titulaire, le
  propriétaire. Les autres profils discutent avec les fournisseurs payés à l'usage
  (OpenRouter, ou Claude et OpenAI par clé d'API), sur le compte du propriétaire. Sans
  fournisseur de ce type, ils cherchent et ajoutent à la main.
- **Discussion partagée** : quand le propriétaire invite quelqu'un dans une discussion
  ouverte avec son abonnement, cette personne y écrit avec cet abonnement. C'est le
  choix du propriétaire, discussion par discussion. Les fournisseurs réservent un
  abonnement à son titulaire : ce partage se fait sous sa responsabilité, et le README
  le dit.
- **Un second profil pour soi** : le propriétaire peut vouloir deux profils, par exemple
  un pour ce qu'il regarde en famille et un pour lui seul, chacun avec ses notes, ses
  avis et ses discussions. Dans Profils, il déclare l'autre profil comme le sien (« Ce
  profil est le mien ») : ce profil utilise alors ses abonnements. Il reste un membre :
  le compte (connexions, modèles, appareils, profils) ne se règle que depuis le profil
  du propriétaire. C'est une déclaration, qu'Askarr ne peut pas vérifier ; l'écran
  rappelle qu'un abonnement est personnel.

### 3.8 Mes goûts

Les notes disent ce qu'une personne a aimé parmi ce qu'elle a vu. L'écran « Mes goûts »,
dans les réglages de chaque profil, dit le reste. Tout y est facultatif :

| Donnée | Ce qu'elle apporte |
|---|---|
| En quelques mots | Un texte libre, 600 caractères au plus, que l'on peut dicter |
| Genres | Aimés ou évités, parmi dix-huit. Un genre évité est une limite |
| Je regarde | Films, séries, animes : ce qui n'est pas coché n'est plus proposé |
| Public | Tous, 10, 12 ou 16 ans et plus, adultes : pour un profil regardé en famille |
| Durée d'un film | La plus longue acceptée |
| Films anciens | L'année avant laquelle rien n'est proposé |

- L'agent reçoit ces goûts avec chaque message d'une discussion. Les genres évités, le
  public, la durée et l'année sont des limites, sauf si la demande dit autre chose ;
  les genres aimés et le texte libre aident à choisir.
- Dans une discussion à plusieurs, il reçoit ceux de chaque personne, texte libre
  compris. Il ne le cite pas, mais peut en reprendre l'idée devant les autres.
- Le public est une consigne donnée à l'agent, pas un filtre : il peut se tromper sur
  ce qui convient à un âge.
- Chaque profil ne voit et ne change que les siens.

### 3.9 Mes abonnements

Chaque profil coche les plateformes de streaming auxquelles il est abonné. Un
abonnement est une plateforme dans un pays : Netflix en France et Netflix aux
États-Unis, regardé avec un VPN, sont deux abonnements.

- La liste des plateformes et des pays vient de TMDB, qui la tient de JustWatch. Elle
  se cherche par nom ; chaque plateforme a son logo.
- Le pays du profil est celui des réglages TMDB du serveur tant qu'il n'en choisit pas
  un autre. Changer de pays garde les abonnements.
- L'agent reçoit les abonnements avec chaque message, et ses outils disent pour chaque
  titre ceux qui l'incluent (`streaming`). Les titres inclus passent d'abord ; avec
  « Seulement mes abonnements », il ne propose qu'eux. C'est une consigne, pas un filtre.
- La fiche d'un titre dit où le regarder : les abonnements du profil d'abord, ceux des
  autres pays compris, puis les autres offres de son pays, et un lien vers la page de
  TMDB. Une proposition incluse dans un abonnement porte « Sur Netflix », ou
  « Sur Netflix US » pour un abonnement d'un autre pays.
- Chaque profil ne voit et ne change que les siens.

### 3.10 À regarder

Sans Radarr, ou sans Sonarr, un titre ne s'ajoute pas au serveur : il se garde « À
regarder », pour le voir sur une plateforme.

- Le bouton « À regarder » remplace « Ajouter » sur une proposition et sur la fiche d'un
  film quand Radarr n'est pas réglé, d'une série quand Sonarr ne l'est pas.
- La liste est dans la Bibliothèque, à côté de la collection : le dernier titre gardé
  d'abord, chacun avec l'abonnement qui l'inclut (« Sur Netflix »), et un filtre par
  abonnement. Sans Radarr ni Sonarr, c'est elle qui s'ouvre d'abord.
- 500 titres au plus. Chaque profil a la sienne.

### 3.11 Sorties à venir

Un titre qui n'est pas encore sorti se précommande : il est ajouté à Radarr ou Sonarr
tout de suite, et récupéré à sa sortie.

- Sa date est celle de sa première sortie : au cinéma dans le pays des réglages TMDB, ou
  sur une plateforme (« Sur Netflix le 14 janv. »), ou la première saison d'une série.
  Il n'y a pas de date numérique pour un film qui sort d'abord au cinéma.
- L'agent cherche ce qui sort dans les neuf prochains mois (mode `upcoming`), avec les
  mêmes critères qu'une découverte, et donne une raison pour chaque titre.
- « Précommander » remplace « Ajouter » ; une fois ajouté, le titre est « Précommandé »
  avec sa date, sur sa fiche et en haut de la collection.
- Une série déjà dans Sonarr dont une saison est annoncée propose « Précommander la saison
  3 » : Sonarr surveille alors cette saison et récupère ses épisodes à leur sortie. Il
  faut que Sonarr connaisse déjà la saison. Seule la saison à venir se précommande ; une
  série mise en pause dans Sonarr le reste. La précommande s'inscrit au journal, avec le
  contrôle de place disque d'un ajout.

## 4. Écrans

Barre d'onglets : **Discussion**, **Recherche**, **Bibliothèque**, **Réglages**.

1. **Appairage** — adresse du serveur, code, puis assistant de connexion.
2. **Discussion** — fil de la discussion courante, cartes de proposition dans le fil ;
   la liste des discussions s'ouvre depuis l'en-tête.
3. **Recherche** — champ, résultats en cartes.
4. **Bibliothèque** — titres possédés et « vus ailleurs », puis fiche détaillée (note,
   avis, date de visionnage).
5. **Détail d'un titre** — ouvert depuis une carte : résumé, distribution, état, fiche.
6. **Réglages** — sections du tableau ci-dessus, dont l'écran **Serveur**.
7. **À propos** — version de l'application et du serveur, licence, mention TMDB
   obligatoire.

Écran « serveur injoignable » : quand le téléphone n'est ni sur le réseau du serveur ni
sur le réseau privé, l'application le dit clairement et propose de réessayer.

## 5. Règles de fonctionnement

- **5 propositions au plus** par réponse. Le serveur refuse un sixième titre : la consigne
  donnée au modèle ne suffit pas.
- **Aucun ajout sans confirmation.** Voir le garde-fou central du [README](README.md).
- **Pas de titre inventé.** Un titre proposé doit avoir été renvoyé par un outil pendant
  la discussion.
- **Titres déjà vus** : écartés, sauf si l'utilisateur les demande (« je veux revoir… »).
- **Titres déjà présents** : proposés avec leur état, sans bouton d'ajout.
- **Séries** : première saison seulement. Les saisons suivantes se demandent dans Sonarr.
- **Animes** : une série d'animation d'origine japonaise est ajoutée dans Sonarr avec le
  type « anime » ; un film d'animation japonais va dans Radarr comme tout film.
- **Films du même nom** : quand un autre film porte le même nom la même année, Radarr
  peut télécharger l'autre, car il reconnaît un fichier à son nom et à son année. Askarr
  choisit alors lui-même, parmi les versions que Radarr accepte, la première qui porte
  l'identifiant du film, et laisse le film non suivi dans Radarr pour que le fichier ne
  soit pas remplacé ensuite. Si aucune version ne dit de quel film il s'agit, la fiche
  d'ajout prévient ; « Ajouter quand même » laisse Radarr choisir. **[Décidé]** le
  2026-12-06. Les séries ne sont pas concernées.
- **Espace disque** : pas d'ajout si l'espace libre du dossier visé est sous le seuil
  réglé (50 Go par défaut **[Proposé]**).
- **Plafond** : au-delà du nombre de messages du jour, l'agent refuse jusqu'au lendemain ;
  la recherche à la main reste disponible.
- **Langue** : l'interface suit la langue du téléphone, modifiable dans les réglages ;
  l'agent répond dans la langue du message.
- **Proposition périmée** : une proposition non confirmée expire après 7 jours
  **[Proposé]** ; son état est revérifié au moment de la confirmation.
- **Toutes les règles sont appliquées par le serveur.** L'application affiche et envoie
  des demandes ; elle ne décide de rien.

## 6. Plus tard

- OpenRouter.
- Notifications (« ton film est disponible »).
- Verrouillage de l'application par empreinte ou visage.
