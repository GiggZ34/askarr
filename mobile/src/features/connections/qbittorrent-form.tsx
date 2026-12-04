import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { usePatchSettings, useSettings, useTestConnection } from '@/api/hooks';
import { Button, ButtonRow, Field, LoadError, Loading, Notice, Paragraph, Section } from '@/components/ui';

import { SaveResult, TestResult } from './feedback';

/**
 * qBittorrent, optional: with it, Askarr shows what the server shares. It has no key:
 * its password takes the place of one.
 */
export function QbittorrentForm() {
  const { t } = useTranslation();
  const settings = useSettings();
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  // A server older than the app.
  if (!settings.data.qbittorrent) return <Notice tone="warning">{t('connection.serverTooOld')}</Notice>;
  return <QbittorrentFields stored={settings.data.qbittorrent} />;
}

function QbittorrentFields({ stored }: { stored: Schemas['QbittorrentView'] }) {
  const { t } = useTranslation();
  const [url, setUrl] = useState(stored.url ?? '');
  const [username, setUsername] = useState(stored.username ?? '');
  const [password, setPassword] = useState('');
  const test = useTestConnection('qbittorrent');
  const save = usePatchSettings('qbittorrent');
  const name = username.trim();

  return (
    <>
      <Paragraph>{t('connection.qbittorrentIntro')}</Paragraph>
      <Section>
        <Field
          label={t('connection.url')}
          value={url}
          onChangeText={setUrl}
          placeholder="http://media:8080"
          keyboardType="url"
        />
        <Field label={t('connection.username')} value={username} onChangeText={setUsername} />
        <Field
          label={t('connection.password')}
          value={password}
          onChangeText={setPassword}
          secureTextEntry
          hint={stored.apiKey.isSet ? t('connection.passwordStored') : undefined}
        />
        <ButtonRow>
          <Button
            title={t('common.test')}
            variant="secondary"
            loading={test.isPending}
            onPress={() =>
              test.mutate({
                ...(url.trim() ? { url: url.trim() } : {}),
                ...(name ? { username: name } : {}),
                ...(password ? { apiKey: password } : {}),
              })
            }
          />
          <Button
            title={t('common.save')}
            loading={save.isPending}
            onPress={() =>
              save.mutate({
                url: url.trim() === '' ? null : url.trim(),
                username: name === '' ? null : name,
                ...(password ? { apiKey: password } : {}),
              })
            }
          />
        </ButtonRow>
        <TestResult test={test} />
        <SaveResult save={save} />
      </Section>
    </>
  );
}
