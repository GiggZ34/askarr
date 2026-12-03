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

const PRIVATE_SUFFIXES = ['.local', '.lan', '.home.arpa', '.internal', '.ts.net'];

function isPrivateIpv4(host: string): boolean {
  const parts = host.split('.').map(Number);
  if (parts.length !== 4 || parts.some((part) => !Number.isInteger(part) || part < 0 || part > 255)) return false;
  const [a, b] = parts;
  return (
    a === 10 ||
    a === 127 ||
    (a === 172 && b >= 16 && b <= 31) ||
    (a === 192 && b === 168) ||
    (a === 169 && b === 254) ||
    // Shared address space, which Tailscale hands out.
    (a === 100 && b >= 64 && b <= 127)
  );
}

/**
 * Whether an address stays on the home network or on a private network such as
 * Tailscale. Anything else may cross the Internet.
 */
export function isPrivateAddress(serverUrl: string): boolean {
  let host: string;
  try {
    host = new URL(serverUrl).hostname.toLowerCase();
  } catch {
    return false;
  }
  if (host.startsWith('[')) {
    const address = host.slice(1, -1);
    return address === '::1' || /^f[cd]/.test(address) || /^fe[89ab]/.test(address);
  }
  if (/^[0-9.]+$/.test(host)) return isPrivateIpv4(host);
  return host === 'localhost' || !host.includes('.') || PRIVATE_SUFFIXES.some((suffix) => host.endsWith(suffix));
}

/** Plain HTTP to an address that is not private: the pairing code and the token travel in the clear. */
export function isUnencryptedPublicAddress(serverUrl: string): boolean {
  return serverUrl.startsWith('http://') && !isPrivateAddress(serverUrl);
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
