# Security

## Reporting a vulnerability

Please do not open a public issue for a security problem.

Report it privately through GitHub: on the repository page, **Security** → **Report a
vulnerability**. Say what you found, how to reproduce it, and what it gives an attacker.

Askarr is maintained by one person in their spare time. I try to answer within a week;
a fix may take longer, and you will be told where it stands. Once it is fixed, the
report is published with credit to you, unless you prefer otherwise.

## Supported versions

Only the latest release, and `main`.

## What Askarr protects

Askarr is made for one owner, on a home network. It protects:

- the keys of your services (TMDB, Radarr, Sonarr, Jellyfin, model providers), encrypted
  in its database;
- the access to your library: nothing is added without a tap in a paired app;
- your ratings, reviews and discussions.

## What it does not protect against

- **Someone who controls the machine it runs on.** They have the database and the key.
- **Someone on your network reading plain HTTP.** Use a private network or an HTTPS
  reverse proxy if that matters to you.
- **A paired phone in the wrong hands.** A paired phone can do everything the owner can,
  including pointing a service to another address. Revoke it with
  `askarr devices revoke`.
- **Someone on your network blocking a pairing.** Five wrong codes cancel the pairing
  codes in progress; that is what makes a code impossible to guess. Create a new one
  with `askarr pair` on the server.

The full threat model is in [docs/conception/07-securite.md](docs/conception/07-securite.md)
(in French).
