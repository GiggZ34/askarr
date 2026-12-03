import Constants from 'expo-constants';
import { Redirect, useLocalSearchParams } from 'expo-router';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert, AppState, Platform } from 'react-native';

import {
  type ApiClient,
  ApiError,
  SERVER_UNREACHABLE,
  UNEXPECTED_RESPONSE,
  createApiClient,
  revokeOwnDevice,
  unwrap,
} from '@/api/client';
import { Button, ButtonRow, Field, Notice, Screen, Section, Title } from '@/components/ui';
import { errorText } from '@/i18n';
import {
  formatPairingCode,
  isCompletePairingCode,
  isUnencryptedPublicAddress,
  normalizeServerAddress,
  readPairingLink,
} from '@/lib/server-address';
import { APP_VERSION, useSession } from '@/session/session';

const wait = (milliseconds: number) => new Promise<void>((resolve) => setTimeout(resolve, milliseconds));

/** Resolves when the app is in the foreground again, or after a while if it never left. */
async function backInForeground(): Promise<void> {
  await wait(700);
  if (AppState.currentState === 'active') return;
  await new Promise<void>((resolve) => {
    const timeout = setTimeout(done, 60_000);
    const subscription = AppState.addEventListener('change', (state) => {
      if (state === 'active') done();
    });
    function done() {
      clearTimeout(timeout);
      subscription.remove();
      resolve();
    }
  });
  await wait(300);
}

/**
 * Checks that the address is an Askarr server.
 *
 * On iOS the very first request to the local network fails while the system asks the
 * person for permission; it is tried once more when they have answered.
 */
async function reachServer(api: ApiClient) {
  try {
    return await unwrap(api.GET('/api/v1/server'));
  } catch (error) {
    if (Platform.OS !== 'ios' || !(error instanceof ApiError) || error.code !== SERVER_UNREACHABLE) throw error;
    await backInForeground();
    return await unwrap(api.GET('/api/v1/server'));
  }
}

export default function PairScreen() {
  const { t } = useTranslation();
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
      {Platform.OS === 'ios' ? <Notice>{t('pair.localNetwork')}</Notice> : null}
    </Screen>
  );
}
