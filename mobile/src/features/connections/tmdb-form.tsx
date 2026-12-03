import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { usePatchSettings, useSettings, useTestConnection } from '@/api/hooks';
import { Button, ButtonRow, Field, LoadError, Loading, Section } from '@/components/ui';
import { deviceCatalogLocale } from '@/i18n';

import { SaveResult, TestResult } from './feedback';

export function TmdbForm() {
  const settings = useSettings();
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  return <TmdbFields stored={settings.data.tmdb} />;
}

function TmdbFields({ stored }: { stored: Schemas['TmdbView'] }) {
  const { t } = useTranslation();
  // Until a key is stored the server only holds its defaults: the phone's locale is a better guess.
  const initial = stored.apiKey.isSet ? { language: stored.language ?? '', region: stored.region ?? '' } : deviceCatalogLocale();
  const [apiKey, setApiKey] = useState('');
  const [language, setLanguage] = useState(initial.language);
  const [region, setRegion] = useState(initial.region);
  const test = useTestConnection('tmdb');
  const save = usePatchSettings('tmdb');

  return (
    <Section>
      <Field
        label={t('connection.apiKey')}
        value={apiKey}
        onChangeText={setApiKey}
        secureTextEntry
        hint={stored.apiKey.isSet ? t('connection.apiKeyStored') : t('connection.tmdbKeyHint')}
      />
      <Field label={t('connection.language')} value={language} onChangeText={setLanguage} placeholder="fr-FR" />
      <Field
        label={t('connection.region')}
        value={region}
        onChangeText={(value) => setRegion(value.toUpperCase())}
        placeholder="FR"
        autoCapitalize="characters"
        maxLength={2}
      />
      <ButtonRow>
        <Button
          title={t('common.test')}
          variant="secondary"
          loading={test.isPending}
          onPress={() => test.mutate(apiKey ? { apiKey } : {})}
        />
        <Button
          title={t('common.save')}
          loading={save.isPending}
          onPress={() => save.mutate({ ...(apiKey ? { apiKey } : {}), language: language.trim(), region: region.trim() })}
        />
      </ButtonRow>
      <TestResult test={test} />
      <SaveResult save={save} />
    </Section>
  );
}
