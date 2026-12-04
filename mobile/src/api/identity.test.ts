import { ApiError, SERVER_UNREACHABLE } from './client';
import { SERVER_CHANGED, ensureSameServer, forgetServerCheck } from './identity';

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
    expect(request.url).toBe('http://192.168.1.20:5056/api/v1/server');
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
