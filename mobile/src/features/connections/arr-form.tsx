import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { type ArrService, useArrOptions, usePatchSettings, useSettings, useTestConnection } from '@/api/hooks';
import { Button, ButtonRow, Choice, Field, LoadError, Loading, Notice, Paragraph, Section, Toggle } from '@/components/ui';
import { errorText } from '@/i18n';

import { SaveResult, TestResult } from './feedback';
import { formatSize, parseSize } from './size';

type ArrView = Omit<Schemas['RadarrView'], 'maxMovieSizeGb'> &
  Partial<Pick<Schemas['RadarrView'], 'maxMovieSizeGb'>> &
  Partial<Pick<Schemas['SonarrView'], 'animeQualityProfileId' | 'animeRootFolderPath' | 'maxSizePerHourGb'>>;

/** Radarr and Sonarr are set up the same way; Sonarr adds optional anime settings. */
export function ArrForm({ service }: { service: ArrService }) {
  const settings = useSettings();
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  return <ArrFields service={service} stored={settings.data[service]} />;
}

function ArrFields({ service, stored }: { service: ArrService; stored: ArrView }) {
  const { t, i18n } = useTranslation();
  const [url, setUrl] = useState(stored.url ?? '');
  const [apiKey, setApiKey] = useState('');
  const [minFreeSpace, setMinFreeSpace] = useState(String(stored.minFreeSpaceGb ?? 50));
  // Radarr limits a film, Sonarr an hour of episode; the service holds the limit itself.
  const sizeField = service === 'radarr' ? 'maxMovieSizeGb' : 'maxSizePerHourGb';
  const [maxSize, setMaxSize] = useState(formatSize(stored[sizeField], i18n.language));
  const [maxSizeRefused, setMaxSizeRefused] = useState(false);
  // A server older than the app does not know size limits: it sends none, not even an empty one.
  const sizeKnown = stored[sizeField] !== undefined;
  const test = useTestConnection(service);
  const save = usePatchSettings(service);
  const configured = Boolean(stored.url) && stored.apiKey.isSet;

  const saveConnection = () => {
    const threshold = Number.parseInt(minFreeSpace, 10);
    const size = sizeKnown ? parseSize(maxSize) : null;
    setMaxSizeRefused(size === undefined);
    if (size === undefined) return;
    save.mutate({
      url: url.trim() === '' ? null : url.trim(),
      ...(apiKey ? { apiKey } : {}),
      ...(Number.isNaN(threshold) ? {} : { minFreeSpaceGb: threshold }),
      ...(sizeKnown ? { [sizeField]: size } : {}),
    });
  };

  return (
    <>
      <Section>
        <Field
          label={t('connection.url')}
          value={url}
          onChangeText={setUrl}
          placeholder={t('connection.urlPlaceholder')}
          keyboardType="url"
        />
        <Field
          label={t('connection.apiKey')}
          value={apiKey}
          onChangeText={setApiKey}
          secureTextEntry
          hint={stored.apiKey.isSet ? t('connection.apiKeyStored') : undefined}
        />
        <Field
          label={t('connection.minFreeSpace')}
          value={minFreeSpace}
          onChangeText={setMinFreeSpace}
          keyboardType="number-pad"
          hint={t('connection.minFreeSpaceHint')}
        />
        {sizeKnown ? (
          <Field
            label={t(service === 'radarr' ? 'connection.maxMovieSize' : 'connection.maxSizePerHour')}
            value={maxSize}
            onChangeText={setMaxSize}
            keyboardType="decimal-pad"
            hint={t(service === 'radarr' ? 'connection.maxMovieSizeHint' : 'connection.maxSizePerHourHint')}
            error={maxSizeRefused ? t('connection.maxSizeInvalid') : undefined}
          />
        ) : null}
        <ButtonRow>
          <Button
            title={t('common.test')}
            variant="secondary"
            loading={test.isPending}
            onPress={() => test.mutate({ ...(url.trim() ? { url: url.trim() } : {}), ...(apiKey ? { apiKey } : {}) })}
          />
          <Button title={t('common.save')} loading={save.isPending} onPress={saveConnection} />
        </ButtonRow>
        <TestResult test={test} />
        <SaveResult save={save} />
      </Section>
      {configured ? <ArrChoices service={service} stored={stored} /> : <Paragraph>{t('connection.choicesAfterSave')}</Paragraph>}
    </>
  );
}

/** Quality profile and root folder, picked among what the service offers right now. */
function ArrChoices({ service, stored }: { service: ArrService; stored: ArrView }) {
  const { t } = useTranslation();
  const options = useArrOptions(service, true);
  const save = usePatchSettings(service);
  const hasAnimeSettings = stored.animeQualityProfileId != null || stored.animeRootFolderPath != null;
  const [animeSeparate, setAnimeSeparate] = useState(hasAnimeSettings);

  if (options.isPending) return <Loading />;
  if (options.isError) {
    return (
      <Section>
        <Notice tone="error">{`${t('connection.choicesUnavailable')} ${errorText(t, options.error)}`}</Notice>
        <Button title={t('common.retry')} variant="secondary" onPress={() => void options.refetch()} />
      </Section>
    );
  }

  const profiles = options.data.qualityProfiles.map((profile) => ({ value: profile.id, label: profile.name }));
  const folders = options.data.rootFolders.map((folder) => ({
    value: folder.path,
    label: folder.path,
    detail: !folder.accessible
      ? t('connection.inaccessible')
      : folder.freeSpaceGb != null
        ? t('connection.freeSpace', { gb: folder.freeSpaceGb })
        : undefined,
    detailTone: folder.accessible ? ('info' as const) : ('error' as const),
  }));

  const toggleAnime = (separate: boolean) => {
    setAnimeSeparate(separate);
    if (!separate && hasAnimeSettings) save.mutate({ animeQualityProfileId: null, animeRootFolderPath: null });
  };

  return (
    <Section>
      <Choice
        label={t('connection.qualityProfile')}
        options={profiles}
        selected={stored.qualityProfileId}
        onSelect={(qualityProfileId) => save.mutate({ qualityProfileId })}
      />
      <Choice
        label={t('connection.rootFolder')}
        options={folders}
        selected={stored.rootFolderPath}
        onSelect={(rootFolderPath) => save.mutate({ rootFolderPath })}
      />
      {service === 'sonarr' ? (
        <>
          <Toggle label={t('connection.animeSeparate')} value={animeSeparate} onChange={toggleAnime} />
          {animeSeparate ? (
            <>
              <Choice
                label={t('connection.animeProfile')}
                options={profiles}
                selected={stored.animeQualityProfileId}
                onSelect={(animeQualityProfileId) => save.mutate({ animeQualityProfileId })}
              />
              <Choice
                label={t('connection.animeFolder')}
                options={folders}
                selected={stored.animeRootFolderPath}
                onSelect={(animeRootFolderPath) => save.mutate({ animeRootFolderPath })}
              />
            </>
          ) : null}
        </>
      ) : null}
      {save.isError ? <Notice tone="error">{errorText(t, save.error)}</Notice> : null}
    </Section>
  );
}
