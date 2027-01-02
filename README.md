# Askarr

Ask for something to watch in your own words. Askarr proposes a few titles and, once you
confirm, adds them to your Radarr or Sonarr, or tells you which of your streaming
subscriptions already has them.

> "A short sci-fi anime, in the spirit of Cowboy Bebop."

Askarr is a small server you run at home and an app on your phone. It does not download
or play anything: that stays with the stack you already have.

**Status: pre-release (0.5).** It works end to end. The server is published as a Docker
image; the Android app is in the releases, and the iOS app is not in the store yet, so
you build it from this repository.

## Where it sits

```mermaid
flowchart LR
    phone["Askarr app<br/>(your phone)"] --> askarr["Askarr server"]

    subgraph home["Your home server"]
        askarr
        radarr["Radarr<br/>films"]
        sonarr["Sonarr<br/>series"]
        prowlarr["Prowlarr<br/>indexers"]
        client["Download client<br/>(qBittorrent…)"]
        jellyfin["Jellyfin<br/>player"]
        files[("Media files")]

        askarr -- "adds what you confirm" --> radarr
        askarr -- "adds what you confirm" --> sonarr
        askarr -. "reads what you watched" .-> jellyfin
        prowlarr --> radarr
        prowlarr --> sonarr
        radarr --> client
        sonarr --> client
        client --> files
        files --> jellyfin
    end

    askarr -- "searches titles" --> tmdb["TMDB"]
    askarr -- "your request" --> model["Claude, OpenAI<br/>or OpenRouter"]
    askarr -. "reads public reviews" .-> letterboxd["Letterboxd<br/>(RSS)"]
```

Askarr talks to Radarr, Sonarr and Jellyfin. Prowlarr and your download client keep
working as they do today; if you give Askarr the address of Prowlarr, it also asks it
whether your indexers have a title before adding it, and if you give it the address of
qBittorrent, it shows what your server shares.

## What you need

- Docker on the machine that already runs your stack.
- Radarr and/or Sonarr, each with a quality profile and a root folder. Without them,
  Askarr still proposes titles and keeps them in a list to watch.
- A TMDB API key (free, from your TMDB account settings).
- A Claude or ChatGPT subscription, an API key from Anthropic or OpenAI, or an
  OpenRouter account.
- Optional: Jellyfin, to import what you have watched.

## Install the server

Create a folder with this `compose.yaml`:

```yaml
services:
  askarr:
    image: ghcr.io/giggz34/askarr:latest
    restart: unless-stopped
    init: true
    ports:
      - "5056:5056"
    volumes:
      - ./data:/data
    cap_drop: [ALL]
    cap_add: [SETUID, SETGID, KILL]
    environment:
      TZ: Europe/Paris
```

```sh
docker compose up -d
docker compose logs askarr                            # shows the first pairing code
docker compose exec -u agent askarr install-claude    # only if you will use Claude
```

The server listens on port **5056** and keeps its data in `./data`.

The image carries OpenAI's Codex. It does not carry Claude Code: `install-claude`
downloads it from Anthropic into your data folder, at the version the image was tested
with. Run it again after updating the image.

To build the image yourself instead: clone this repository and run
`docker compose -f docker/compose.yaml up -d --build`.

## Install the app

The app is not in the stores yet.

- **Android**: download `askarr-<version>.apk` from the
  [latest release](https://github.com/GiggZ34/askarr/releases/latest) and open it on
  the phone.
- **iOS**: build it yourself, as below.

To build the app yourself:

```sh
cd mobile
pnpm install
npx expo run:ios        # needs Xcode
npx expo run:android    # needs the Android SDK
```

## First start

1. Open the app, enter the address of the server (for example
   `http://192.168.1.20:5056`) and the pairing code from the logs.
2. Follow the assistant: TMDB key, then the address and API key of Radarr, Sonarr and
   Jellyfin.
3. Connect a model, in Settings → Models:

   | | With your subscription | With an API key |
   |---|---|---|
   | **Claude** | Run on the server: `docker compose exec -u agent askarr claude auth login` | Enter the key in the app |
   | **OpenAI** | Tap "Sign in" in the app and enter the code on OpenAI's site | Enter the key in the app |
   | **OpenRouter** | — | Sign in on OpenRouter's page from the app and paste the code it shows, or enter a key; then keep the models you want |

4. Ask for something in the Discussion tab.

## Good to know

- **Nothing is added without your tap.** The agent can only propose, five titles at
  most.
- **Reaching it from outside.** The app accepts plain HTTP only on a private address:
  your home network, `.local`, `.lan`, or Tailscale (`.ts.net` and `100.x` addresses).
  A public address needs HTTPS, behind a reverse proxy. Away from home, a private network
  such as Tailscale is the simplest. Do not open port 5056 to the internet.
- **The server proves who it is.** At pairing, the app keeps the server's key and checks
  it each time it connects. If another server answers at that address, the app stops and
  says so.
- **Pair another phone.** Settings → Devices in a paired app, or on the server:
  `docker compose exec askarr askarr pair`. The server address can be changed there
  too.
- **Remove a phone.** `docker compose exec askarr askarr devices list`, then
  `docker compose exec askarr askarr devices revoke <id>` (or `--all`).
- **Sign out, delete an account.** In Settings, anyone can sign out; their data stays
  on the server. A member of the household can also delete their account, which erases
  their ratings, reviews, conversations, list to watch and subscriptions. The owner can
  only sign out.
- **Update.** `docker compose pull && docker compose up -d`, then `install-claude`
  again if you use Claude.
- **Backup.** Stop the container and copy `./data`. It holds the database and the
  key that encrypts your service keys; keep them together.
- **Subscriptions.** Use your own, for yourself. Usage counts against the limits of your
  plan. The providers' rules change; with an API key, none of this applies.
- **Several people.** The phone you pair with a code is yours: you own the account
  (connections, models, devices). Everyone else signs in with their own account of your
  Jellyfin and gets a profile, with their own ratings, reviews, watch history and
  conversations; the library is shared. A subscription stays yours alone: the others
  talk to the agent through OpenRouter or an API key, on your account. If you keep a
  second profile for yourself, mark it as yours in Settings → Profiles and it runs on
  your subscriptions too; do not mark someone else's.
- **Choosing together.** Mention someone in a message ("tonight with @Camille"). They
  get an invitation; once they accept it, the agent looks for what suits you both, and
  they can write in the conversation. It keeps the provider you opened it with: on a subscription, the
  person you invite then writes on your subscription. The providers reserve a
  subscription to its holder, so this is yours to decide; with an API key or
  OpenRouter, nothing of the kind applies.
- **Your taste.** In Settings → My profile → My taste, say what you like and what you
  avoid. The agent reads it with each message.
- **Streaming subscriptions.** In Settings → My profile → My subscriptions, list the
  platforms you pay for, each in its country. A title says where it streams, and when
  one of your subscriptions has it, Askarr offers "To watch" first and keeps adding it
  to Radarr or Sonarr as a second choice. The list to watch is in the Library.
- **Titles still to come.** Askarr shows the release date of a film or season not out
  yet, in cinemas or on a platform, and lets you pre-order it in Radarr or Sonarr.
- **Seasons and episodes.** The page of a series lists its seasons, and a season its
  episodes with what the library holds of each. Ask for one episode or a whole season:
  Sonarr monitors just that. Describe an episode to the agent and it reads the season
  to find which one it is.
- **Cinephiles you follow** (optional). In Settings → My profile → Letterboxd, name up to
  50 public Letterboxd accounts. Askarr reads their RSS feed every 6 hours and keeps
  their reviews, so they add up beyond the 50 the feed shows. The agent uses them, and
  you can ask for the films one of them liked. It only reads; nothing is posted to
  Letterboxd.
- **What the agent reads about a title.** Its TMDB details and keywords, a few viewers'
  reviews from TMDB, the reviews of the cinephiles you follow, and your own ratings,
  reviews and watch history.
- **Daily limit.** 50 messages a day for each profile by default, to protect your plan.
  Change it in Settings → General.
- **Size limits.** In Settings → Connections, set the largest size of a film (Radarr)
  and the largest size per hour of episode (Sonarr). Askarr writes them into Radarr and
  Sonarr, so they apply to everything those download, not only to what Askarr adds.
- **Nothing to download, nothing added** (optional). Connect Prowlarr in Settings →
  Connections: Askarr then shows how many releases your indexers have for a title, leaves
  out of its lists the titles they do not have, and refuses to add one unless you insist.
- **Video on demand** (optional). Connect Dispatcharr in Settings → Connections: Askarr
  then knows which films and series you can watch right away, proposes those first, and
  opens them in Jellyfin.
- **What you share** (optional). Connect qBittorrent in Settings → Connections: the
  Library then opens a Sharing page with what your server has sent, and the files where
  its sharing counts most (few people have them, some wait for them).
- **Search in your reviews** (optional). Set `ASKARR_RAG_ENABLED=true`,
  `ASKARR_RAG_PROVIDER` (`voyage` or `mistral`) and `ASKARR_RAG_API_KEY` in the compose
  file.
- **Other settings of the server** (port, PostgreSQL or MySQL, reverse proxy) are listed
  in [.env.example](.env.example).

## What leaves your server

| Goes to | What |
|---|---|
| Anthropic, OpenAI or OpenRouter | Your messages and what the agent reads: titles, ratings, parts of your reviews, your watch history |
| TMDB | The search terms. The app loads posters from TMDB directly |
| Letterboxd, if you follow accounts | The names of the accounts whose public feed it reads |
| Voyage AI or Mistral, if the review search is on | The text of your reviews and of the searches in them |
| Radarr, Sonarr, Jellyfin | Nothing that leaves your network |

Askarr sends nothing to its authors. There is no telemetry.

## More

- Report a security problem: [SECURITY.md](SECURITY.md)
- Contribute, or run it for development: [CONTRIBUTING.md](CONTRIBUTING.md)
- Design of the project, in French: [docs/conception](docs/conception)

## Credits

<img src="docs/assets/tmdb.svg" alt="TMDB" height="14">

This product uses the TMDB API but is not endorsed or certified by TMDB.

Askarr is an independent project, not affiliated with Anthropic, OpenAI, OpenRouter,
TMDB, Letterboxd, Radarr, Sonarr, Prowlarr, qBittorrent, Dispatcharr or Jellyfin.

## License

[MIT](LICENSE)
