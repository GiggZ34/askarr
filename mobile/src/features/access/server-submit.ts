import type { TFunction } from 'i18next';

import { ApiError, UNEXPECTED_RESPONSE, createApiClient, revokeOwnDevice } from '@/api/client';
import { isUnencryptedPublicAddress } from '@/lib/server-address';
import { APP_VERSION, type Session } from '@/session/session';

import { reachServer } from './reach';

/**
 * Why nothing can be sent to this address: over the Internet in plain HTTP, the token
 * could be read on the way. Null when the address is fine: private, or HTTPS.
 */
export function unencryptedProblem(t: TFunction, serverUrl: string): string | null {
  return isUnencryptedPublicAddress(serverUrl) ? t('errors.https_required') : null;
}

/** A client for the Askarr server at this address, once it answered as one. */
export async function askarrAt(serverUrl: string) {
  const api = createApiClient({ baseUrl: serverUrl, appVersion: APP_VERSION });
  const server = await reachServer(api);
  if (typeof server?.serverId !== 'string') throw new ApiError(0, UNEXPECTED_RESPONSE, 'Not an Askarr server');
  return api;
}

/**
 * Keeps the session of a device the server just registered. When the phone cannot keep
 * its token, the device is unusable: it is removed from the server, then the error goes on.
 */
export async function keepOrRevoke(keep: () => Promise<void>, session: Session): Promise<void> {
  try {
    await keep();
  } catch (error) {
    await revokeOwnDevice({
      baseUrl: session.serverUrl,
      appVersion: APP_VERSION,
      token: session.token,
      deviceId: session.deviceId,
    });
    throw error;
  }
}
