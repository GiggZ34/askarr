import Constants from 'expo-constants';
import { Redirect, useLocalSearchParams, useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert, Platform } from 'react-native';

import { ApiError, UNEXPECTED_RESPONSE, createApiClient, revokeOwnDevice, unwrap } from '@/api/client';
import { Button, ButtonRow, Field, Notice, Screen, Section, Title } from '@/components/ui';
import { reachServer } from '@/features/access/reach';
import { errorText } from '@/i18n';
import {
  formatPairingCode,
  isCompletePairingCode,
  isUnencryptedPublicAddress,
  normalizeServerAddress,
  readPairingLink,
} from '@/lib/server-address';
import { APP_VERSION, useSession } from '@/session/session';

export default function PairScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const { state, pair } = useSession();
  const link = useLocalSearchParams<{ url?: string; code?: string }>();
  const [address, setAddress] = useState('');
  const [code, setCode] = useState('');
  const [name, setName] = useState(Constants.deviceName ?? (Platform.OS === 'ios' ? 'iPhone' : 'Android'));
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  // A scanned QR code opens `askarr://pair?url=…&code=…` and fills the form.
  useEffect(() => {
    const fromLink = readPairingLink(link);
    if (fromLink.url) setAddress(fromLink.url);
    if (fromLink.code) setCode(fromLink.code);
  }, [link.url, link.code]); // eslint-disable-line react-hooks/exhaustive-deps

  if (state.status === 'paired') return <Redirect href="/" />;

  const submit = () => {
    const serverUrl = normalizeServerAddress(address);
    if (!serverUrl) return setProblem(t('pair.invalidAddress'));
    if (!isCompletePairingCode(code)) return setProblem(t('pair.incompleteCode'));
    if (name.trim() === '') return setProblem(t('pair.nameRequired'));
    setProblem(null);

    // Over the Internet in plain HTTP, the code and the token could be read on the way.
    if (isUnencryptedPublicAddress(serverUrl)) {
      Alert.alert(t('pair.unencryptedTitle'), t('pair.unencryptedBody'), [
        { text: t('common.cancel'), style: 'cancel' },
        { text: t('pair.unencryptedContinue'), style: 'destructive', onPress: () => void pairWith(serverUrl) },
      ]);
      return;
    }
    void pairWith(serverUrl);
  };

  const pairWith = async (serverUrl: string) => {
    setBusy(true);
    setProblem(null);
    try {
      const api = createApiClient({ baseUrl: serverUrl, appVersion: APP_VERSION });
      const server = await reachServer(api);
      if (typeof server?.serverId !== 'string') throw new ApiError(0, UNEXPECTED_RESPONSE, 'Not an Askarr server');
      const paired = await unwrap(
        api.POST('/api/v1/pairing', {
          body: {
            code: formatPairingCode(code),
            deviceName: name.trim(),
            platform: Platform.OS === 'ios' ? 'ios' : 'android',
            appVersion: APP_VERSION,
          },
        }),
      );
      try {
        await pair({
          serverUrl,
          serverId: paired.server.serverId,
          token: paired.token,
          deviceId: paired.device.id,
          role: 'owner',
        });
      } catch (error) {
        // The token could not be kept, so the device the server just registered is unusable.
        await revokeOwnDevice({
          baseUrl: serverUrl,
          appVersion: APP_VERSION,
          token: paired.token,
          deviceId: paired.device.id,
        });
        throw error;
      }
    } catch (error) {
      setProblem(errorText(t, error));
      setBusy(false);
    }
  };

  return (
    <Screen inset>
      <Title>{t('pair.title')}</Title>
      <Section>
        <Field
          label={t('pair.address')}
          value={address}
          onChangeText={setAddress}
          placeholder={t('pair.addressPlaceholder')}
          keyboardType="url"
          hint={t('pair.addressHint')}
        />
        <Field
          label={t('pair.code')}
          value={code}
          onChangeText={(value) => setCode(formatPairingCode(value))}
          placeholder="K7M2-9QXD"
          autoCapitalize="characters"
          maxLength={9}
          mono
          hint={t('pair.codeHint')}
        />
        <Field label={t('pair.deviceName')} value={name} onChangeText={setName} autoCapitalize="sentences" maxLength={64} />
        <ButtonRow>
          <Button title={t('pair.submit')} loading={busy} onPress={submit} />
        </ButtonRow>
        {problem ? <Notice tone="error">{problem}</Notice> : null}
      </Section>
      <ButtonRow>
        <Button title={t('pair.jellyfin')} variant="ghost" onPress={() => router.replace('/sign-in')} />
      </ButtonRow>
      {Platform.OS === 'ios' ? <Notice>{t('pair.localNetwork')}</Notice> : null}
    </Screen>
  );
}
