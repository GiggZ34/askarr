import { useQueryClient } from '@tanstack/react-query';
import { useRouter } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert } from 'react-native';

import { ApiError } from '@/api/client';
import { SERVER_CHANGED } from '@/api/identity';
import { Button, ButtonRow, Field, Notice, Screen, Section } from '@/components/ui';
import { usePairAgain } from '@/features/access/pair-again';
import { errorText } from '@/i18n';
import { isUnencryptedPublicAddress, normalizeServerAddress } from '@/lib/server-address';
import { usePairedSession, useSession } from '@/session/session';

/** A new address for the paired server. The pairing is kept when the same server answers there. */
export default function AddressScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const queryClient = useQueryClient();
  const session = usePairedSession();
  const { moveServer } = useSession();
  const pairAgain = usePairAgain();
  const [address, setAddress] = useState(session.serverUrl);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [otherServer, setOtherServer] = useState(false);

  const submit = () => {
    const serverUrl = normalizeServerAddress(address);
    setOtherServer(false);
    if (!serverUrl) return setProblem(t('pair.invalidAddress'));
    setProblem(null);
    // Over the Internet in plain HTTP, the token could be read on the way.
    if (isUnencryptedPublicAddress(serverUrl)) {
      Alert.alert(t('pair.unencryptedTitle'), t('address.unencryptedBody'), [
        { text: t('common.cancel'), style: 'cancel' },
        { text: t('address.unencryptedContinue'), style: 'destructive', onPress: () => void save(serverUrl) },
      ]);
      return;
    }
    void save(serverUrl);
  };

  const save = async (serverUrl: string) => {
    setBusy(true);
    try {
      await moveServer(serverUrl);
      // What failed at the old address is asked again at the new one.
      await queryClient.invalidateQueries();
      router.back();
    } catch (error) {
      const changed = error instanceof ApiError && error.code === SERVER_CHANGED;
      setOtherServer(changed);
      setProblem(changed ? t('address.otherServer') : errorText(t, error));
      setBusy(false);
    }
  };

  return (
    <Screen>
      <Section>
        <Field
          label={t('address.label')}
          value={address}
          onChangeText={setAddress}
          placeholder={t('pair.addressPlaceholder')}
          keyboardType="url"
          autoCapitalize="none"
          autoCorrect={false}
          mono
          hint={t('address.hint')}
        />
      </Section>
      {problem ? <Notice tone="error">{problem}</Notice> : null}
      <ButtonRow>
        <Button
          title={t('address.save')}
          variant={otherServer ? 'secondary' : 'primary'}
          loading={busy}
          onPress={submit}
        />
      </ButtonRow>
      {otherServer ? (
        <ButtonRow>
          <Button title={t('pairAgain.action')} onPress={pairAgain} />
        </ButtonRow>
      ) : null}
    </Screen>
  );
}
