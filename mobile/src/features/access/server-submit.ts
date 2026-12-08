import type { TFunction } from 'i18next';
import { Alert } from 'react-native';

import { ApiError, UNEXPECTED_RESPONSE, createApiClient, revokeOwnDevice } from '@/api/client';
import { isUnencryptedPublicAddress } from '@/lib/server-address';
import { APP_VERSION, type Session } from '@/session/session';

import { reachServer } from './reach';

/**
 * Goes on at once, or after the person accepted the risk: over the Internet in plain
 * HTTP, what is sent and the token could be read on the way. `body` says what is at stake.
 */
export function afterUnencryptedWarning(
  t: TFunction,
  serverUrl: string,
  texts: { body: string; continue: string },
  go: () => void,
): void {
  if (!isUnencryptedPublicAddress(serverUrl)) {
    go();
    return;
  }
  Alert.alert(t('pair.unencryptedTitle'), texts.body, [
    { text: t('common.cancel'), style: 'cancel' },
    { text: texts.continue, style: 'destructive', onPress: go },
  ]);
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
