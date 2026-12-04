import { ApiError, createApiClient, unwrap } from './client';

/** Another Askarr installation answers at the address this phone was paired with. */
export const SERVER_CHANGED = 'server_changed';

/** How long a successful check stands before the server is asked again. */
const FRESH_MS = 60_000;

export type KnownServer = { baseUrl: string; serverId: string; appVersion: string };

let last: { key: string; at: number; check: Promise<void> } | null = null;

/**
 * Makes sure the server at this address is the installation the phone was paired with,
 * before the device token is sent to it: an address can lead elsewhere one day (another
 * machine took the IP, another network has the same name). The question is asked
 * without the token.
 */
export function ensureSameServer(server: KnownServer): Promise<void> {
  const key = `${server.baseUrl}\n${server.serverId}`;
  if (last && last.key === key && Date.now() - last.at < FRESH_MS) return last.check;
  const check = verify(server);
  last = { key, at: Date.now(), check };
  // A failed check is asked again at the next call.
  check.catch(() => {
    if (last?.check === check) last = null;
  });
  return check;
}

async function verify(server: KnownServer): Promise<void> {
  const api = createApiClient({ baseUrl: server.baseUrl, appVersion: server.appVersion });
  const answer = await unwrap(api.GET('/api/v1/server'));
  if (answer?.serverId !== server.serverId) {
    throw new ApiError(0, SERVER_CHANGED, 'Another server answers at this address.');
  }
}

/** For the tests: forgets the last check. */
export function forgetServerCheck(): void {
  last = null;
}
