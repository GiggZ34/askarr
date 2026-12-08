import { useTranslation } from 'react-i18next';
import { Alert } from 'react-native';

import { useEraseAccount, useMe, useRevokeDevice } from '@/api/hooks';
import { Divider, Row, Section } from '@/components/ui';
import { errorText } from '@/i18n';
import { useSession } from '@/session/session';

/**
 * Signing out, and for a member, erasing their account. The owner's account is the
 * installation: it is not erased from a phone.
 */
export function AccountSection({ owner }: { owner: boolean }) {
  const { t } = useTranslation();
  const { unpair } = useSession();
  const me = useMe();
  const revoke = useRevokeDevice();
  const erase = useEraseAccount();

  const signOut = () => {
    Alert.alert(t('account.signOutConfirm'), undefined, [
      { text: t('common.cancel'), style: 'cancel' },
      {
        text: t('account.signOut'),
        style: 'destructive',
        onPress: () => {
          const id = me.data?.device.id;
          // The phone leaves even if the server cannot be told: it can remove the device later.
          if (!id) return void unpair();
          revoke.mutate(id, { onSettled: () => void unpair() });
        },
      },
    ]);
  };

  const eraseAccount = () => {
    Alert.alert(t('account.eraseConfirm'), t('account.eraseBody'), [
      { text: t('common.cancel'), style: 'cancel' },
      {
        text: t('account.eraseAction'),
        style: 'destructive',
        onPress: () =>
          erase.mutate(undefined, {
            onSuccess: () => void unpair(),
            onError: (error) => Alert.alert(errorText(t, error)),
          }),
      },
    ]);
  };

  return (
    <Section title={t('account.title')} rows>
      <Row label={t('account.signOut')} tone="accent" onPress={signOut} />
      {owner ? null : (
        <>
          <Divider />
          <Row label={t('account.erase')} tone="danger" onPress={eraseAccount} />
        </>
      )}
    </Section>
  );
}
