# Contributing

Thank you for looking at Askarr. It is a small project with one maintainer; a short
issue describing what you want to change is the best start, before any large pull
request.

## Before you open a pull request

```sh
just check      # format, lint, and the API description
just test       # tests on SQLite
just test-db    # the same on PostgreSQL, MySQL and MariaDB, when you touched the database
cd mobile && pnpm typecheck && pnpm test
```

- One change per pull request, with tests for what it changes.
- When the API changes, regenerate its description and the app's types:
  `just openapi`, then `cd mobile && pnpm api:types`.
- Say in the pull request what you checked and what you did not.

## Rules of the code

- **The agent only proposes.** Nothing under `server/src/agent`, `server/src/tools` or
  `server/src/proposals.rs` may add a title; a test enforces it.
- **No secret in a log, an error message or an API answer.**
- **No address, host name or key of a real installation** in the code, the tests or the
  documentation.
- Code and comments in English. The design documents in `docs/conception` are in
  French, and are updated with the code they describe.
- The app says little and uses line icons, no emoji.

## Security problems

Not in an issue: see [SECURITY.md](SECURITY.md).
