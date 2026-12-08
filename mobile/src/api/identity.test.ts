import { ApiError, SERVER_UNREACHABLE } from './client';
import * as ed from '@noble/ed25519';

import {
  HTTPS_REQUIRED,
  SERVER_CHANGED,
  ensureSameServer,
  forgetServerCheck,
  fromBase64Url,
  proves,
  toBase64Url,
} from './identity';

const server = { baseUrl: 'http://192.168.1.20:5056', serverId: 'installation-a', appVersion: '0.1.0' };

function answering(serverId: string) {
  return jest.fn(
    async (_request: Request) =>
      new Response(JSON.stringify({ serverId, version: '0.1.0', minAppVersion: '0.1.0' }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      }),
  );
}

describe('ensureSameServer', () => {
  const realFetch = globalThis.fetch;
  beforeEach(() => forgetServerCheck());
  afterEach(() => {
    globalThis.fetch = realFetch;
  });

  it('accepts the installation the phone was paired with, without sending the token', async () => {
    const fetchMock = answering('installation-a');
    globalThis.fetch = fetchMock as unknown as typeof fetch;

    await ensureSameServer(server);

    const request = fetchMock.mock.calls[0][0];
    expect(request.url).toMatch(/^http:\/\/192\.168\.1\.20:5056\/api\/v1\/server\?challenge=[\w-]{43}$/);
    expect(request.headers.get('Authorization')).toBeNull();
  });

  it('refuses another installation at the same address', async () => {
    globalThis.fetch = answering('installation-b') as unknown as typeof fetch;

    const refused = ensureSameServer(server);

    await expect(refused).rejects.toBeInstanceOf(ApiError);
    await expect(refused).rejects.toMatchObject({ code: SERVER_CHANGED });
  });

  it('asks once for calls made together, and again after a failure', async () => {
    const fetchMock = answering('installation-a');
    globalThis.fetch = fetchMock as unknown as typeof fetch;
    await Promise.all([ensureSameServer(server), ensureSameServer(server), ensureSameServer(server)]);
    expect(fetchMock).toHaveBeenCalledTimes(1);

    forgetServerCheck();
    const down = jest.fn(async () => {
      throw new Error('Network request failed');
    });
    globalThis.fetch = down as unknown as typeof fetch;
    await expect(ensureSameServer(server)).rejects.toMatchObject({ code: SERVER_UNREACHABLE });
    await expect(ensureSameServer(server)).rejects.toMatchObject({ code: SERVER_UNREACHABLE });
    expect(down).toHaveBeenCalledTimes(2);
  });

  it('does not take a check of one installation for another', async () => {
    const fetchMock = answering('installation-a');
    globalThis.fetch = fetchMock as unknown as typeof fetch;
    await ensureSameServer(server);
    await expect(ensureSameServer({ ...server, serverId: 'installation-c' })).rejects.toMatchObject({
      code: SERVER_CHANGED,
    });
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});

describe('the proof of the server', () => {
  const realFetch = globalThis.fetch;
  const real = ed.utils.randomSecretKey();
  const realKey = toBase64Url(ed.getPublicKey(real));
  const impostor = ed.utils.randomSecretKey();
  beforeEach(() => forgetServerCheck());
  afterEach(() => {
    globalThis.fetch = realFetch;
  });

  /** A server that signs each challenge with `secret`. */
  function signing(serverId: string, secret: Uint8Array) {
    return jest.fn(async (request: Request) => {
      const challenge = new URL(request.url).searchParams.get('challenge') ?? '';
      const message = new TextEncoder().encode(`askarr server proof v1\n${serverId}\n${challenge}`);
      const body = {
        serverId,
        version: '0.5.0',
        minAppVersion: '0.1.0',
        identityKey: toBase64Url(ed.getPublicKey(secret)),
        proof: toBase64Url(ed.sign(message, secret)),
      };
      return new Response(JSON.stringify(body), { status: 200, headers: { 'content-type': 'application/json' } });
    });
  }

  it('accepts the server that signs with the key kept at pairing', async () => {
    globalThis.fetch = signing('installation-a', real) as unknown as typeof fetch;
    await expect(ensureSameServer({ ...server, identityKey: realKey })).resolves.toBe(realKey);
  });

  it('refuses a server that has the id but not the key', async () => {
    globalThis.fetch = signing('installation-a', impostor) as unknown as typeof fetch;
    await expect(ensureSameServer({ ...server, identityKey: realKey })).rejects.toMatchObject({ code: SERVER_CHANGED });
  });

  it('refuses a server that gives no proof when a key is kept', async () => {
    globalThis.fetch = answering('installation-a') as unknown as typeof fetch;
    await expect(ensureSameServer({ ...server, identityKey: realKey })).rejects.toMatchObject({ code: SERVER_CHANGED });
  });

  it('learns the key of the same server for a phone paired before keys', async () => {
    globalThis.fetch = signing('installation-a', real) as unknown as typeof fetch;
    await expect(ensureSameServer(server)).resolves.toBe(realKey);
  });

  it('sends nothing to a public address in plain HTTP', async () => {
    const fetchMock = signing('installation-a', real);
    globalThis.fetch = fetchMock as unknown as typeof fetch;
    await expect(ensureSameServer({ ...server, baseUrl: 'http://media.example.com:5056' })).rejects.toMatchObject({
      code: HTTPS_REQUIRED,
    });
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('reads back what it writes in base64url', () => {
    const bytes = Uint8Array.from([0, 1, 2, 250, 251, 252, 253]);
    expect(fromBase64Url(toBase64Url(bytes))).toEqual(bytes);
    expect(proves(realKey, 'not-a-proof', 'installation-a', 'x')).toBe(false);
  });
});
