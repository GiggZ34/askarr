import createClient from 'openapi-fetch';

import type { components, paths } from './schema';

export type Schemas = components['schemas'];
export type ApiClient = ReturnType<typeof createClient<paths>>;

const APP_VERSION_HEADER = 'X-Askarr-App-Version';
const TIMEOUT_MS = 15_000;
/**
 * For what asks the indexers, then Radarr or Sonarr: the server itself gives them more
 * than a minute, and a long series takes its time. Giving up sooner showed the server
 * as unreachable while it was adding the title.
 */
const SLOW_TIMEOUT_MS = 120_000;
const SLOW_CALLS: [method: string, path: RegExp][] = [
  ['POST', /\/api\/v1\/proposals\/[^/]+\/confirm$/],
  ['POST', /\/api\/v1\/library\/additions$/],
  // Sonarr reads a series it is given for an episode before the episode can be asked for.
  ['POST', /\/api\/v1\/library\/episodes$/],
  ['GET', /\/api\/v1\/titles\/[^/]+\/[^/]+\/sources$/],
];

/** How long a call may wait for its answer, in milliseconds. */
export function timeoutFor(method: string, url: string): number {
  const path = url.split('?')[0];
  const slow = SLOW_CALLS.some(([slowMethod, slowPath]) => slowMethod === method.toUpperCase() && slowPath.test(path));
  return slow ? SLOW_TIMEOUT_MS : TIMEOUT_MS;
}

/**
 * Any failure of a call to the server. `code` is the server's stable error code and
 * the key of the text shown to the person.
 */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly details: unknown = {},
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

/** The request never got an answer: wrong address, server down, phone off the network. */
export const SERVER_UNREACHABLE = 'server_unreachable';
/** Something answered, but not in the shape the Askarr server uses. */
export const UNEXPECTED_RESPONSE = 'unexpected_response';

async function fetchWithTimeout(request: Request): Promise<Response> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutFor(request.method, request.url));
  try {
    return await fetch(request, { signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}

export function createApiClient(options: { baseUrl: string; appVersion: string; token?: string }): ApiClient {
  const client = createClient<paths>({ baseUrl: options.baseUrl, fetch: fetchWithTimeout });
  client.use({
    onRequest({ request }) {
      request.headers.set(APP_VERSION_HEADER, options.appVersion);
      if (options.token) request.headers.set('Authorization', `Bearer ${options.token}`);
      return request;
    },
  });
  return client;
}

/**
 * Removes a device with its own token, when this phone cannot keep that token and so
 * could never use the device. Best effort: the failure that led here is what matters.
 */
export async function revokeOwnDevice(options: {
  baseUrl: string;
  appVersion: string;
  token: string;
  deviceId: string;
}): Promise<void> {
  try {
    await createApiClient(options).DELETE('/api/v1/devices/{id}', { params: { path: { id: options.deviceId } } });
  } catch {
    // The server keeps the device; it can be removed from another one.
  }
}

export function toApiError(status: number, body: unknown): ApiError {
  const error = (body as { error?: { code?: unknown; message?: unknown; details?: unknown } } | null | undefined)?.error;
  if (error && typeof error.code === 'string') {
    return new ApiError(status, error.code, typeof error.message === 'string' ? error.message : '', error.details ?? {});
  }
  return new ApiError(status, UNEXPECTED_RESPONSE, `HTTP ${status}`);
}

/** Resolves to the data of a call, or throws an `ApiError`. */
export async function unwrap<T>(call: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<T> {
  let result: { data?: T; error?: unknown; response: Response };
  try {
    result = await call;
  } catch (cause) {
    throw new ApiError(0, SERVER_UNREACHABLE, cause instanceof Error ? cause.message : String(cause));
  }
  if (result.response.ok) return result.data as T;
  throw toApiError(result.response.status, result.error);
}
