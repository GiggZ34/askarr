import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { usePatchSettings, useSettings, useTestConnection } from '@/api/hooks';
import { Button, ButtonRow, Field, LoadError, Loading, Notice, Paragraph, Section } from '@/components/ui';

import { SaveResult, TestResult } from './feedback';

/**
 * Prowlarr, optional: with it, Askarr knows whether the indexers have a title before it
 * is added.
 */
export function ProwlarrForm() {
  const { t } = useTranslation();
  const settings = useSettings();
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  // A server older than the app.
  if (!settings.data.prowlarr) return <Notice tone="warning">{t('connection.serverTooOld')}</Notice>;
  return <ProwlarrFields stored={settings.data.prowlarr} />;
}

function ProwlarrFields({ stored }: { stored: Schemas['ProwlarrView'] }) {
  const { t } = useTranslation();
  const [url, setUrl] = useState(stored.url ?? '');
  const [apiKey, setApiKey] = useState('');
  const test = useTestConnection('prowlarr');
  const save = usePatchSettings('prowlarr');

  return (
    <>
      <Paragraph>{t('connection.prowlarrIntro')}</Paragraph>
      <Section>
        <Field
          label={t('connection.url')}
          value={url}
          onChangeText={setUrl}
          placeholder="http://media:9696"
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
      </Section>
    </>
  );
}
