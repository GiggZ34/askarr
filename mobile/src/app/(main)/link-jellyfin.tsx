import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { useLinkJellyfin, useMe } from '@/api/hooks';
import { Button, ButtonRow, Field, LoadError, Loading, Notice, Paragraph, Screen, Section } from '@/components/ui';
import { errorText } from '@/i18n';

/**
 * Links a member's profile to their Jellyfin account. Their ratings and reviews stay;
 * what they watched in Jellyfin is added.
 */
export default function LinkJellyfinScreen() {
  const { t } = useTranslation();
  const me = useMe();
  const link = useLinkJellyfin();
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');

  if (me.isPending) return <Loading />;
  if (me.isError) return <LoadError error={me.error} onRetry={() => void me.refetch()} />;

  const linked = me.data.profile.jellyfin;
  if (linked) {
    return (
      <Screen>
        <Notice tone="success">{t('linkJellyfin.linked', { name: linked })}</Notice>
        <Paragraph>{t('linkJellyfin.linkedNote')}</Paragraph>
      </Screen>
    );
  }

  return (
    <Screen>
      <Paragraph>{t('linkJellyfin.intro')}</Paragraph>
      <Notice tone="success">{t('linkJellyfin.keeps')}</Notice>
      <Section>
        <Field
          label={t('signIn.username')}
          value={username}
          onChangeText={setUsername}
          autoCapitalize="none"
          autoCorrect={false}
          autoComplete="username"
        />
        <Field
          label={t('signIn.password')}
          value={password}
          onChangeText={setPassword}
          secureTextEntry
          autoComplete="password"
          hint={t('linkJellyfin.passwordNote')}
        />
        <ButtonRow>
          <Button
            title={t('linkJellyfin.submit')}
            disabled={username.trim() === '' || password === ''}
            loading={link.isPending}
            onPress={() => link.mutate({ username: username.trim(), password }, { onSuccess: () => setPassword('') })}
          />
        </ButtonRow>
        {link.isError ? <Notice tone="error">{errorText(t, link.error)}</Notice> : null}
      </Section>
      <Paragraph>{t('linkJellyfin.after')}</Paragraph>
    </Screen>
  );
}
