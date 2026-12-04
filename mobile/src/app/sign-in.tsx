import Constants from 'expo-constants';
import { Redirect, useRouter } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert, Platform } from 'react-native';

import { ApiError, UNEXPECTED_RESPONSE, createApiClient, revokeOwnDevice, unwrap } from '@/api/client';
import { Button, ButtonRow, Field, Notice, Paragraph, Screen, Section, Title } from '@/components/ui';
import { reachServer } from '@/features/access/reach';
import { errorText } from '@/i18n';
import { isUnencryptedPublicAddress, normalizeServerAddress } from '@/lib/server-address';
import { APP_VERSION, useSession } from '@/session/session';

/**
 * Signing in with an account of the installation's Jellyfin: how everyone but the owner
 * gets in. The first sign-in creates the person's profile on the server.
 */
export default function SignInScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const { state, pair } = useSession();
  const [address, setAddress] = useState('');
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  if (state.status === 'paired') return <Redirect href="/" />;

  const submit = () => {
    const serverUrl = normalizeServerAddress(address);
    if (!serverUrl) return setProblem(t('pair.invalidAddress'));
    if (username.trim() === '') return setProblem(t('signIn.usernameRequired'));
    if (password === '') return setProblem(t('signIn.passwordRequired'));
    setProblem(null);

    // Over the Internet in plain HTTP, the password and the token could be read on the way.
    if (isUnencryptedPublicAddress(serverUrl)) {
      Alert.alert(t('pair.unencryptedTitle'), t('signIn.unencryptedBody'), [
        { text: t('common.cancel'), style: 'cancel' },
        { text: t('signIn.unencryptedContinue'), style: 'destructive', onPress: () => void signInTo(serverUrl) },
      ]);
      return;
    }
    void signInTo(serverUrl);
  };

  const signInTo = async (serverUrl: string) => {
    setBusy(true);
    setProblem(null);
    try {
      const api = createApiClient({ baseUrl: serverUrl, appVersion: APP_VERSION });
      const server = await reachServer(api);
      if (typeof server?.serverId !== 'string') throw new ApiError(0, UNEXPECTED_RESPONSE, 'Not an Askarr server');
      const signedIn = await unwrap(
        api.POST('/api/v1/session/jellyfin', {
          body: {
            username: username.trim(),
            password,
            deviceName: Constants.deviceName ?? (Platform.OS === 'ios' ? 'iPhone' : 'Android'),
            platform: Platform.OS === 'ios' ? 'ios' : 'android',
            appVersion: APP_VERSION,
          },
        }),
      );
      try {
        // Nothing to set up for a member: the connection assistant is the owner's.
        await pair(
          {
            serverUrl,
            serverId: signedIn.server.serverId,
            token: signedIn.token,
            deviceId: signedIn.device.id,
            role: signedIn.profile.role,
          },
          { fresh: false },
        );
      } catch (error) {
        // The token could not be kept, so the device the server just registered is unusable.
        await revokeOwnDevice({
          baseUrl: serverUrl,
          appVersion: APP_VERSION,
          token: signedIn.token,
          deviceId: signedIn.device.id,
        });
        throw error;
      }
    } catch (error) {
      const refused = error instanceof ApiError && error.code === 'jellyfin_unauthorized';
      setProblem(refused ? t('signIn.refused') : errorText(t, error));
      setBusy(false);
    }
  };

  return (
    <Screen inset>
      <Title>{t('signIn.title')}</Title>
      <Paragraph>{t('signIn.intro')}</Paragraph>
      <Section>
        <Field
          label={t('pair.address')}
          value={address}
          onChangeText={setAddress}
          placeholder={t('pair.addressPlaceholder')}
          keyboardType="url"
          hint={t('pair.addressHint')}
        />
        <Field label={t('signIn.username')} value={username} onChangeText={setUsername} autoComplete="username" />
        <Field
          label={t('signIn.password')}
          value={password}
          onChangeText={setPassword}
          secureTextEntry
          autoComplete="current-password"
          hint={t('signIn.passwordNote')}
        />
        <ButtonRow>
          <Button title={t('signIn.submit')} loading={busy} onPress={submit} />
        </ButtonRow>
        {problem ? <Notice tone="error">{problem}</Notice> : null}
      </Section>
      <ButtonRow>
        <Button title={t('signIn.code')} variant="ghost" onPress={() => router.replace('/pair')} />
      </ButtonRow>
      {Platform.OS === 'ios' ? <Notice>{t('pair.localNetwork')}</Notice> : null}
    </Screen>
  );
}
