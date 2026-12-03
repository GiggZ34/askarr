import { ApiError, SERVER_UNREACHABLE, UNEXPECTED_RESPONSE, toApiError, unwrap } from './client';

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
