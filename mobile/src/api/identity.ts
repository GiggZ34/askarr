import * as ed from '@noble/ed25519';
import { sha512 } from '@noble/hashes/sha2.js';

import { isUnencryptedPublicAddress } from '@/lib/server-address';

import { ApiError, createApiClient, unwrap } from './client';

// The signature is checked in JavaScript: React Native has no Web Crypto to do it.
ed.hashes.sha512 = sha512;

/** Another Askarr installation answers at the address this phone was paired with. */
export const SERVER_CHANGED = 'server_changed';
/** An address on the Internet in plain HTTP: nothing is sent there. */
export const HTTPS_REQUIRED = 'https_required';

/** Signed before the server id and the challenge, as the server does. */
const PROOF_CONTEXT = 'askarr server proof v1';

/** How long a successful check stands before the server is asked again. */
const FRESH_MS = 60_000;

export type KnownServer = {
  baseUrl: string;
  serverId: string;
  appVersion: string;
  /** The public key kept at pairing. Absent for a phone paired before servers had one. */
  identityKey?: string | null;
};

let last: { key: string; at: number; check: Promise<string | null> } | null = null;

/**
 * Makes sure the server at this address is the installation the phone was paired with,
 * before the device token is sent to it. The server signs a random challenge with its
 * key, checked against the key kept at pairing: an address can lead elsewhere one day,
 * and the server id alone is public. The question is asked without the token.
 *
 * Gives the key the server showed, for a phone that has none kept yet: it keeps it from
 * then on, the server id being the same.
 */
export function ensureSameServer(server: KnownServer): Promise<string | null> {
  if (isUnencryptedPublicAddress(server.baseUrl)) {
    return Promise.reject(new ApiError(0, HTTPS_REQUIRED, 'A public address needs HTTPS.'));
  }
  const key = `${server.baseUrl}\n${server.serverId}\n${server.identityKey ?? ''}`;
  if (last && last.key === key && Date.now() - last.at < FRESH_MS) return last.check;
  const check = verify(server);
  last = { key, at: Date.now(), check };
  // A failed check is asked again at the next call.
  check.catch(() => {
    if (last?.check === check) last = null;
  });
  return check;
}

async function verify(server: KnownServer): Promise<string | null> {
  const api = createApiClient({ baseUrl: server.baseUrl, appVersion: server.appVersion });
  const challenge = randomChallenge();
  const answer = await unwrap(api.GET('/api/v1/server', { params: { query: { challenge } } }));
  const changed = () => new ApiError(0, SERVER_CHANGED, 'Another server answers at this address.');
  if (answer?.serverId !== server.serverId) throw changed();
  if (!server.identityKey) return typeof answer.identityKey === 'string' ? answer.identityKey : null;
  if (!answer.proof || !proves(server.identityKey, answer.proof, server.serverId, challenge)) throw changed();
  return server.identityKey;
}

/** Whether `proof` is the signature of the challenge by the key kept at pairing. */
export function proves(identityKey: string, proof: string, serverId: string, challenge: string): boolean {
  try {
    const message = new TextEncoder().encode(`${PROOF_CONTEXT}\n${serverId}\n${challenge}`);
    return ed.verify(fromBase64Url(proof), message, fromBase64Url(identityKey));
  } catch {
    // A key or a proof of the wrong size proves nothing.
    return false;
  }
}

/** 32 random bytes, base64url: a challenge never asked before. */
function randomChallenge(): string {
  const bytes = new Uint8Array(32);
  const crypto = (globalThis as { crypto?: { getRandomValues?: (array: Uint8Array) => Uint8Array } }).crypto;
  if (crypto?.getRandomValues) {
    crypto.getRandomValues(bytes);
  } else {
    // Without a source of randomness in the engine: the time and Math.random, enough
    // for a challenge that only has to differ from every earlier one.
    for (let i = 0; i < bytes.length; i += 1) bytes[i] = Math.floor(Math.random() * 256);
    const now = Date.now();
    for (let i = 0; i < 6; i += 1) bytes[i] ^= (now / 256 ** i) & 0xff;
  }
  return toBase64Url(bytes);
}

const ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';

export function toBase64Url(bytes: Uint8Array): string {
  let text = '';
  for (let i = 0; i < bytes.length; i += 3) {
    const chunk = (bytes[i] << 16) | ((bytes[i + 1] ?? 0) << 8) | (bytes[i + 2] ?? 0);
    const chars = i + 2 < bytes.length ? 4 : i + 1 < bytes.length ? 3 : 2;
    for (let j = 0; j < chars; j += 1) text += ALPHABET[(chunk >> (18 - 6 * j)) & 63];
  }
  return text;
}

export function fromBase64Url(text: string): Uint8Array {
  const values = [...text].map((char) => {
    const value = ALPHABET.indexOf(char);
    if (value < 0) throw new Error('not base64url');
    return value;
  });
  const bytes: number[] = [];
  for (let i = 0; i < values.length; i += 4) {
    const chunk = values.slice(i, i + 4);
    const bits = chunk.reduce((sum, value, j) => sum | (value << (18 - 6 * j)), 0);
    bytes.push((bits >> 16) & 0xff);
    if (chunk.length > 2) bytes.push((bits >> 8) & 0xff);
    if (chunk.length > 3) bytes.push(bits & 0xff);
  }
  return Uint8Array.from(bytes);
}

/** For the tests: forgets the last check. */
export function forgetServerCheck(): void {
  last = null;
}
