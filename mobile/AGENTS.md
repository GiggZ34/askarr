# Askarr mobile app

Expo / React Native app that drives the Askarr server. Design documents are in
`docs/conception/` (French); the API is described by `api/openapi.json`.

## Before touching an Expo API

Expo changes between SDK releases. Read the `expo` version in `package.json` and check
the matching documentation (`https://docs.expo.dev/versions/v<major>.0.0/`) rather than
relying on memory.

## Commands

```bash
pnpm install
npx expo install <package>   # instead of `pnpm add`, for SDK-compatible versions
pnpm typecheck
pnpm test
pnpm api:types               # regenerate src/api/schema.d.ts from ../api/openapi.json
npx expo start               # Metro, for a development build
```

## Builds

Build locally and install directly on the devices: `npx expo run:ios --device`,
`npx expo run:android --device`. Cloud builds (EAS) cost money: do not start one
unless the owner asked for it, after the local build was tested and validated.

## Rules

- Routes live in `src/app/` (Expo Router). Components, hooks and helpers live outside it.
- `ios/` and `android/` are generated; configure native behaviour in `app.json`.
- No business rule in the app: states, checks and error codes come from the server.
- Every text shown goes through `src/i18n` (French and English).
- `src/api/schema.d.ts` is generated; never edit it by hand.
- Code, comments and commits in English.
