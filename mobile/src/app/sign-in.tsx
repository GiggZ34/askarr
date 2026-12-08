import Constants from 'expo-constants';
import { Redirect, useRouter } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Platform } from 'react-native';

import { ApiError, unwrap } from '@/api/client';
import { Button, ButtonRow, Field, Notice, Paragraph, Screen, Section, Title } from '@/components/ui';
import { afterUnencryptedWarning, askarrAt, keepOrRevoke } from '@/features/access/server-submit';
import { errorText } from '@/i18n';
import { normalizeServerAddress } from '@/lib/server-address';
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

    afterUnencryptedWarning(
      t,
      serverUrl,
      { body: t('signIn.unencryptedBody'), continue: t('signIn.unencryptedContinue') },
      () => void signInTo(serverUrl),
    );
  };

  const signInTo = async (serverUrl: string) => {
    setBusy(true);
    setProblem(null);
    try {
      const api = await askarrAt(serverUrl);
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
      const session = {
        serverUrl,
        serverId: signedIn.server.serverId,
        token: signedIn.token,
        deviceId: signedIn.device.id,
        role: signedIn.profile.role,
      };
      // Nothing to set up for a member: the connection assistant is the owner's.
      await keepOrRevoke(() => pair(session, { fresh: false }), session);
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
