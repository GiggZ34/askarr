import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert } from 'react-native';

import { revokeOwnDevice } from '@/api/client';
import { ensureSameServer } from '@/api/identity';
import { APP_VERSION, type Session, useSession } from '@/session/session';

/**
 * Takes this phone off the server it leaves, so that its token stops working there.
 * Only once that server proved to be the one paired, asked without the token. Best
 * effort: unreachable, the device stays listed and is removed from another phone.
 */
async function forgetDevice(session: Session): Promise<void> {
  try {
    await ensureSameServer({
      baseUrl: session.serverUrl,
      serverId: session.serverId,
      appVersion: APP_VERSION,
      identityKey: session.identityKey,
    });
  } catch {
    return;
  }
  await revokeOwnDevice({
    baseUrl: session.serverUrl,
    appVersion: APP_VERSION,
    token: session.token,
    deviceId: session.deviceId,
  });
}

/** Forgets the paired server once the person confirms: pairing again needs a new code. */
export function usePairAgain(): () => void {
  const { t } = useTranslation();
  const { state, unpair } = useSession();
  const session = state.status === 'paired' ? state.session : null;
  return useCallback(() => {
    Alert.alert(t('pairAgain.title'), t('pairAgain.body'), [
      { text: t('common.cancel'), style: 'cancel' },
      {
        text: t('pairAgain.confirm'),
        style: 'destructive',
        onPress: () => {
          // The phone forgets at once; the server is told after, without waiting.
          void unpair();
          if (session) void forgetDevice(session);
        },
      },
    ]);
  }, [t, unpair, session]);
}
