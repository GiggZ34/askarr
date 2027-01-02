import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { usePatchSettings, useServerStatus, useSettings, useTestConnection } from '@/api/hooks';
import { Button, ButtonRow, Field, LoadError, Loading, Notice, Section } from '@/components/ui';

import { SaveResult, TestResult } from './feedback';

/**
 * Dispatcharr, optional: with it, Askarr knows which films and series can be watched
 * right away, as video on demand.
 */
export function DispatcharrForm() {
  const { t } = useTranslation();
  const settings = useSettings();
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  // A server older than the app.
  if (!settings.data.dispatcharr) return <Notice tone="warning">{t('connection.serverTooOld')}</Notice>;
  return <DispatcharrFields stored={settings.data.dispatcharr} />;
}

function DispatcharrFields({ stored }: { stored: Schemas['DispatcharrView'] }) {
  const { t } = useTranslation();
  const [url, setUrl] = useState(stored.url ?? '');
  const [apiKey, setApiKey] = useState('');
  const test = useTestConnection('dispatcharr');
  const save = usePatchSettings('dispatcharr');
  const status = useServerStatus().data?.services.dispatcharr;
  const movies = status?.vodMovies;
  const series = status?.vodSeries;

  return (
    <Section>
      <Field
        label={t('connection.url')}
        value={url}
        onChangeText={setUrl}
        placeholder="http://media:9191"
        keyboardType="url"
      />
      <Field
        label={t('connection.apiKey')}
        value={apiKey}
        onChangeText={setApiKey}
        secureTextEntry
        hint={stored.apiKey.isSet ? t('connection.apiKeyStored') : undefined}
      />
      <ButtonRow>
        <Button
          title={t('common.test')}
          variant="secondary"
          loading={test.isPending}
          onPress={() => test.mutate({ ...(url.trim() ? { url: url.trim() } : {}), ...(apiKey ? { apiKey } : {}) })}
        />
        <Button
          title={t('common.save')}
          loading={save.isPending}
          onPress={() => save.mutate({ url: url.trim() === '' ? null : url.trim(), ...(apiKey ? { apiKey } : {}) })}
        />
      </ButtonRow>
      <TestResult test={test} />
      <SaveResult save={save} />
      {status?.reachable && movies != null && series != null ? (
        <Notice tone="success">
          {t('connection.vodCount', {
            movies: t('connection.vodMovies', { count: movies }),
            series: t('connection.vodSeries', { count: series }),
          })}
        </Notice>
      ) : null}
    </Section>
  );
}
