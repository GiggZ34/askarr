import {
  ApiError,
  SERVER_UNREACHABLE,
  UNEXPECTED_RESPONSE,
  revokeOwnDevice,
  timeoutFor,
  toApiError,
  unwrap,
} from './client';

const response = (status: number) => ({ ok: status >= 200 && status < 300, status }) as Response;

describe('toApiError', () => {
  it('keeps the code, the message and the details the server sent', () => {
    const error = toApiError(400, {
      error: { code: 'validation_failed', message: 'url: invalid', details: { fields: { url: 'invalid' } } },
    });
    expect(error).toBeInstanceOf(ApiError);
    expect(error.status).toBe(400);
    expect(error.code).toBe('validation_failed');
    expect(error.details).toEqual({ fields: { url: 'invalid' } });
  });

  it('flags an answer that is not in the server shape', () => {
    expect(toApiError(404, '<html>Not found</html>').code).toBe(UNEXPECTED_RESPONSE);
    expect(toApiError(500, undefined).code).toBe(UNEXPECTED_RESPONSE);
  });
});

describe('timeoutFor', () => {
  const server = 'http://media:5056/api/v1';

  it('waits longer for what asks the indexers, Radarr or Sonarr', () => {
    expect(timeoutFor('POST', `${server}/proposals/abc/confirm?force=true`)).toBe(120_000);
    expect(timeoutFor('POST', `${server}/library/additions`)).toBe(120_000);
    expect(timeoutFor('GET', `${server}/titles/tv/73223/sources`)).toBe(120_000);
  });

  it('keeps the short wait for every other call', () => {
    expect(timeoutFor('GET', `${server}/library/additions`)).toBe(15_000);
    expect(timeoutFor('POST', `${server}/proposals/abc/dismiss`)).toBe(15_000);
    expect(timeoutFor('GET', `${server}/titles/tv/73223`)).toBe(15_000);
  });
});

describe('revokeOwnDevice', () => {
  const device = { baseUrl: 'http://media:5056', appVersion: '0.1.0', token: 'device-token', deviceId: 'abc' };
  const realFetch = globalThis.fetch;
  afterEach(() => {
    globalThis.fetch = realFetch;
  });

  it('removes the device with its own token', async () => {
    const fetchMock = jest.fn(async (_request: Request) => new Response(null, { status: 204 }));
    globalThis.fetch = fetchMock as unknown as typeof fetch;

    await revokeOwnDevice(device);

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const request = fetchMock.mock.calls[0][0];
    expect(request.method).toBe('DELETE');
    expect(request.url).toBe('http://media:5056/api/v1/devices/abc');
    expect(request.headers.get('Authorization')).toBe('Bearer device-token');
  });

  it('does not fail when the server no longer answers', async () => {
    globalThis.fetch = jest.fn(async () => {
      throw new TypeError('Network request failed');
    }) as unknown as typeof fetch;

    await expect(revokeOwnDevice(device)).resolves.toBeUndefined();
  });
});

describe('unwrap', () => {
  it('returns the data of a successful call', async () => {
    await expect(unwrap(Promise.resolve({ data: { ok: true }, response: response(200) }))).resolves.toEqual({
      ok: true,
    });
  });

  it('returns nothing for an empty success', async () => {
    await expect(unwrap(Promise.resolve({ response: response(204) }))).resolves.toBeUndefined();
  });

  it('throws the server error of a failed call', async () => {
    const call = Promise.resolve({
      error: { error: { code: 'pairing_code_invalid', message: 'nope', details: {} } },
      response: response(400),
    });
    await expect(unwrap(call)).rejects.toMatchObject({ status: 400, code: 'pairing_code_invalid' });
  });

  it('reports a request that got no answer as an unreachable server', async () => {
    await expect(unwrap(Promise.reject(new TypeError('Network request failed')))).rejects.toMatchObject({
      status: 0,
      code: SERVER_UNREACHABLE,
    });
  });
});
