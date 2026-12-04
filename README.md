# Askarr

Ask for something to watch in your own words; Askarr proposes a few titles and, once you
confirm, adds them to your Radarr or Sonarr.

> "A short sci-fi anime, in the spirit of Cowboy Bebop."

Askarr is a small server you run at home and an app on your phone. An AI agent reads
your request, searches TMDB, looks at what you already have and at what you rated, and
proposes at most five titles. Nothing is added without your tap.

**Status: pre-release (0.1).** The server and the app work end to end. The app is not in
the stores yet and no image is published: for now you build both from this repository.

## What it does

- Finds films, series and anime on TMDB, by text or by criteria.
- Shows what is already in Radarr and Sonarr, and what is downloading.
- Proposes titles for a request in plain words, with a reason for each.
- Adds a title to Radarr or Sonarr when you confirm it.
- Keeps your ratings and reviews, imports your watch history from Jellyfin, and uses
  them to choose.
- Optionally searches your reviews by meaning ("in the tone of what I wrote about
  Arrival").

## What it does not do

- It does not download or play anything: that stays with your existing stack (Radarr,
  Sonarr, your download client, Jellyfin).
- It does not add anything on its own. The agent can only propose.
- It has no accounts and no cloud: one owner, one server, the phones that owner pairs.

## How it fits together

```
phone app ──HTTP──► Askarr server ──► TMDB
                         │        ──► Radarr / Sonarr / Jellyfin (your network)
                         │        ──► Voyage AI or Mistral (optional review search)
                         └─ runs ──► Claude Code or Codex ──► the model provider
```

The server is one Rust binary with a SQLite database (PostgreSQL and MySQL are also
supported). The agent is one of two programs published by their makers, Claude Code and
Codex, started by the server for each message and given only Askarr's own tools.

## Install the server

You need Docker, a TMDB API key (free, from your TMDB account settings), and Radarr
and/or Sonarr.

```sh
git clone https://github.com/GiggZ34/askarr.git
cd askarr
docker compose -f docker/compose.yaml up -d --build
docker compose -f docker/compose.yaml logs askarr    # shows the first pairing code
```

The server listens on port 5056 and keeps everything in `docker/data`. The build
downloads Claude Code and Codex at fixed versions and checks them against the checksums
their publishers give.

Useful commands:

```sh
docker compose -f docker/compose.yaml exec askarr askarr pair             # a new pairing code
docker compose -f docker/compose.yaml exec askarr askarr devices list
docker compose -f docker/compose.yaml exec askarr askarr devices revoke <id>
docker compose -f docker/compose.yaml exec askarr askarr devices revoke --all
```

### Settings of the server

Everyday settings (services, keys, limits) are made in the app. The environment only
carries what the server needs to start:

| Variable | Default | Meaning |
|---|---|---|
| `ASKARR_PORT` | `5056` | Port the server listens on |
| `ASKARR_DATA_DIR` | `/data` | Where the database and the key are kept |
| `ASKARR_PUBLIC_URL` | — | Address the phones use; adds a QR code to `askarr pair` |
| `ASKARR_DATABASE_URL` | SQLite in the data folder | `postgres://…` or `mysql://…` instead |
| `ASKARR_SECRET_KEY` | — | Master key in base64 (32 bytes). Empty: one is created in the data folder |
| `ASKARR_TRUST_PROXY` | `false` | Read the phone's address from `X-Forwarded-For`. Only if the server's port is reachable through your proxy alone |
| `ASKARR_LOG_LEVEL` | `info` | `debug`, `info`, `warn`, `error` |
| `ASKARR_RAG_ENABLED` | `false` | Search in reviews; needs the two variables below |
| `ASKARR_RAG_PROVIDER` | — | `voyage` or `mistral` |
| `ASKARR_RAG_API_KEY` | — | Key of that provider |
| `ASKARR_RAG_MODEL` | provider's default | `voyage-4` or `mistral-embed` by default |
| `TZ` | `UTC` | Time zone; sets when the daily message limit starts again |

`.env.example` lists them all.

## Install the app

The app is an Expo (React Native) project. Until it is in the stores, build it yourself:

```sh
cd mobile
pnpm install
npx expo run:ios        # needs Xcode
npx expo run:android    # needs the Android SDK
```

Then, in the app: enter the address of the server (for example
`http://192.168.1.20:5056`) and the pairing code, and follow the assistant to connect
TMDB, Radarr, Sonarr and Jellyfin.

The phone must be able to reach the server: same Wi-Fi, or a private network such as
Tailscale.

## Connect a model

Askarr answers with Claude or with OpenAI's models. Each can be paid for in two ways.

| | Subscription | API key |
|---|---|---|
| **Claude** | Run `docker compose -f docker/compose.yaml exec -u agent askarr claude auth login` on the server. The `-u agent` matters. | Entered in the app |
| **OpenAI** | In the app: Settings → Models → OpenAI → Sign in. You enter a code on OpenAI's site. | Entered in the app |

With a subscription, Askarr never sees your password or your tokens: you sign in to the
publisher's own program, which keeps its sign-in in its folder of the data volume.

### Rules of the subscriptions

Read the terms of your provider before using a subscription. As we understand the public
texts:

- **Use your own subscription, for yourself.** An installation has one owner. Do not
  share an installation connected with a subscription, and do not connect someone
  else's.
- **Anthropic** does not let another application offer the Claude sign-in or handle its
  credentials. Askarr therefore only shows the command to run. Usage counts against the
  limits of your plan, which assume "ordinary, individual usage".
- **OpenAI** allows the sign-in used here for local and open-source applications, not
  for commercial or hosted services.
- These rules change. If in doubt, use an API key: none of this applies to it.

This is a reading of public documents, not legal advice.

## What leaves your server

| Goes to | What |
|---|---|
| The model provider (Anthropic or OpenAI) | Your messages and what the tools return: titles, ratings, parts of your reviews, your watch history |
| TMDB | The search terms. The app loads posters from TMDB directly |
| Voyage AI or Mistral, if the review search is on | The text of your reviews and of the searches in them |
| Radarr, Sonarr, Jellyfin | Nothing that leaves your network |

Askarr sends nothing to its authors. There is no telemetry.

## Security

- The app talks to the server over plain HTTP by default, which suits a home network.
  From outside, use a private network (Tailscale, WireGuard) or an HTTPS reverse proxy;
  do not expose port 5056 to the internet as it is.
- A phone is paired with a one-time code and then holds a token, kept in the system
  keychain. `askarr devices revoke` removes a phone.
- Service keys are encrypted in the database with a master key kept beside it. Back up
  both, or enter the keys again after a restore.
- In the image, the agent programs run as a second user that cannot read the database
  or the master key, and they get only Askarr's tools: no shell, no files, no web.

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Your data

Everything is in the data folder (`docker/data` with the example): the database
`askarr.db`, the master key `secret.key`, and the folders of the agent programs. To back
up, stop the container and copy the folder. A sign-in by subscription is not meant to be
moved to another machine: sign in again there.

## Development

```sh
just dev        # server with fake services and a fake model: no account needed
just test       # tests on SQLite
just test-db    # the same on PostgreSQL, MySQL and MariaDB (needs Docker)
just check      # format, lint, API description
```

The design of the project is in [docs/conception](docs/conception) (in French). See
[CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## Credits and trademarks

<img src="docs/assets/tmdb.svg" alt="TMDB" height="14">

This product uses the TMDB API but is not endorsed or certified by TMDB.

Askarr is an independent project. It is not affiliated with or endorsed by Anthropic,
OpenAI, TMDB, Radarr, Sonarr or Jellyfin. Claude and Claude Code are trademarks of
Anthropic; Codex and ChatGPT are trademarks of OpenAI.

## License

[MIT](LICENSE)
