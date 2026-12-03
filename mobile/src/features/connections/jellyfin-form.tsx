import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import {
  useJellyfinConnect,
  useJellyfinDisconnect,
  useJellyfinSync,
  usePatchSettings,
  useSettings,
  useTestConnection,
} from '@/api/hooks';
import { Button, ButtonRow, Field, LoadError, Loading, Notice, Row, Section } from '@/components/ui';
import { currentLanguage, errorText } from '@/i18n';

import { SaveResult, TestResult } from './feedback';

/** How often the settings are read again while the first import runs on the server. */
const FIRST_IMPORT_POLL_MS = 3000;

export function JellyfinForm() {
  const settings = useSettings();
  const queryClient = useQueryClient();
  const { refetch } = settings;
  const connected = settings.data?.jellyfin.connected ?? false;
  const lastSyncAt = settings.data?.jellyfin.lastSyncAt ?? null;

  // Connecting starts an import in the background: its date is waited for here.
  const waiting = connected && lastSyncAt === null;
  useEffect(() => {
    if (!waiting) return;
    const timer = setInterval(() => void refetch(), FIRST_IMPORT_POLL_MS);
    return () => clearInterval(timer);
  }, [waiting, refetch]);

  // An import that ended changed what the lists of titles show as watched.
  const seen = useRef(lastSyncAt);
  useEffect(() => {
    if (seen.current === lastSyncAt) return;
    seen.current = lastSyncAt;
    if (lastSyncAt !== null) void queryClient.invalidateQueries({ queryKey: ['titles'] });
  }, [lastSyncAt, queryClient]);

  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  const jellyfin = settings.data.jellyfin;
  return jellyfin.connected ? <Connected stored={jellyfin} /> : <SignIn stored={jellyfin} />;
}

function SignIn({ stored }: { stored: Schemas['JellyfinView'] }) {
  const { t } = useTranslation();
  const [url, setUrl] = useState(stored.url ?? '');
  const [username, setUsername] = useState(stored.userName ?? '');
  const [password, setPassword] = useState('');
  const connect = useJellyfinConnect();

  return (
    <Section>
      <Field
        label={t('connection.url')}
        value={url}
        onChangeText={setUrl}
        placeholder="http://media:8096"
        keyboardType="url"
      />
      <Field label={t('connection.username')} value={username} onChangeText={setUsername} />
      <Field
        label={t('connection.password')}
        value={password}
        onChangeText={setPassword}
        secureTextEntry
        hint={t('connection.passwordHint')}
      />
      <Button
        title={t('connection.connect')}
        loading={connect.isPending}
        disabled={url.trim() === '' || username.trim() === ''}
        onPress={() =>
          connect.mutate({ url: url.trim(), username: username.trim(), password }, { onSuccess: () => setPassword('') })
        }
      />
      {connect.isError ? <Notice tone="error">{errorText(t, connect.error)}</Notice> : null}
    </Section>
  );
}

function Connected({ stored }: { stored: Schemas['JellyfinView'] }) {
  const { t } = useTranslation();
  const [syncInterval, setSyncInterval] = useState(String(stored.syncIntervalHours ?? 6));
  const test = useTestConnection('jellyfin');
  const disconnect = useJellyfinDisconnect();
  const save = usePatchSettings('jellyfin');
  const sync = useJellyfinSync();
  const hours = Number.parseInt(syncInterval, 10);
  const lastImport = stored.lastSyncAt
    ? new Date(stored.lastSyncAt).toLocaleString(currentLanguage(), { dateStyle: 'medium', timeStyle: 'short' })
    : t('connection.neverImported');

  return (
    <>
      <Section>
        <Notice tone="success">{t('connection.connectedAs', { name: stored.userName ?? '' })}</Notice>
        <Row label={t('connection.url')} value={stored.url ?? ''} />
        <ButtonRow>
          <Button title={t('common.test')} variant="secondary" loading={test.isPending} onPress={() => test.mutate({})} />
          <Button
            title={t('connection.disconnect')}
            variant="danger"
            loading={disconnect.isPending}
            onPress={() => disconnect.mutate()}
          />
        </ButtonRow>
        <TestResult test={test} />
        {disconnect.isError ? <Notice tone="error">{errorText(t, disconnect.error)}</Notice> : null}
      </Section>
      <Section title={t('connection.history')} footer={t('connection.historyNote')}>
        <Row label={t('connection.lastImport')} value={lastImport} />
        <Button title={t('connection.importNow')} loading={sync.isPending} onPress={() => sync.mutate()} />
        {sync.isError ? <Notice tone="error">{errorText(t, sync.error)}</Notice> : null}
        {sync.isSuccess ? (
          <Notice tone="success">
            {t('connection.imported', {
              created: sync.data.created,
              updated: sync.data.updated,
              ignored: sync.data.ignored,
            })}
          </Notice>
        ) : null}
      </Section>
      <Section>
        <Field
          label={t('connection.syncInterval')}
          value={syncInterval}
          onChangeText={setSyncInterval}
          keyboardType="number-pad"
        />
        <Button
          title={t('common.save')}
          loading={save.isPending}
          disabled={Number.isNaN(hours)}
          onPress={() => save.mutate({ syncIntervalHours: hours })}
        />
        <SaveResult save={save} />
      </Section>
    </>
  );
}
