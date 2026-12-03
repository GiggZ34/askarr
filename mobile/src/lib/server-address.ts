/** Port the Askarr server listens on unless the installer changed it. */
export const DEFAULT_PORT = 5056;

/**
 * Turns what a person types into the base address of a server.
 *
 * `media` becomes `http://media:5056`. An address written with its scheme is taken as
 * given, so `https://askarr.example.org` keeps the standard port.
 */
export function normalizeServerAddress(input: string): string | null {
  const typed = input.trim();
  if (typed === '') return null;
  const hasScheme = /^[a-z][a-z0-9+.-]*:\/\//i.test(typed);
  let url: URL;
  try {
    url = new URL(hasScheme ? typed : `http://${typed}`);
  } catch {
    return null;
  }
  if (url.protocol !== 'http:' && url.protocol !== 'https:') return null;
  if (url.hostname === '' || url.username !== '' || url.password !== '' || url.search !== '' || url.hash !== '') {
    return null;
  }
  if (!hasScheme && url.port === '') url.port = String(DEFAULT_PORT);
  return `${url.protocol}//${url.host}${url.pathname.replace(/\/+$/, '')}`;
}

const CODE_LENGTH = 8;

/** Shows a pairing code the way the server prints it: `K7M2-9QXD`. */
export function formatPairingCode(input: string): string {
  const characters = input.toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, CODE_LENGTH);
  return characters.length > CODE_LENGTH / 2
    ? `${characters.slice(0, CODE_LENGTH / 2)}-${characters.slice(CODE_LENGTH / 2)}`
    : characters;
}

export function isCompletePairingCode(input: string): boolean {
  return formatPairingCode(input).length === CODE_LENGTH + 1;
}

/** Content of the QR code another phone scans to pair with the same server. */
export function pairingLink(serverUrl: string, code: string): string {
  return `askarr://pair?url=${encodeURIComponent(serverUrl)}&code=${encodeURIComponent(code)}`;
}

function single(value: string | string[] | undefined): string | undefined {
  return Array.isArray(value) ? value[0] : value;
}

/** Reads the parameters of an `askarr://pair` link. Missing or malformed parts are dropped. */
export function readPairingLink(params: {
  url?: string | string[];
  code?: string | string[];
}): { url?: string; code?: string } {
  const url = normalizeServerAddress(single(params.url) ?? '') ?? undefined;
  const code = formatPairingCode(single(params.code) ?? '');
  return { url, code: code === '' ? undefined : code };
}
