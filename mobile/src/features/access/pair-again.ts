import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert } from 'react-native';

import { useSession } from '@/session/session';

/** Forgets the paired server once the person confirms: pairing again needs a new code. */
export function usePairAgain(): () => void {
  const { t } = useTranslation();
  const { unpair } = useSession();
  return useCallback(() => {
    Alert.alert(t('pairAgain.title'), t('pairAgain.body'), [
      { text: t('common.cancel'), style: 'cancel' },
      { text: t('pairAgain.confirm'), style: 'destructive', onPress: () => void unpair() },
    ]);
  }, [t, unpair]);
}
