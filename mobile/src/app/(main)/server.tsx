import { useRouter } from 'expo-router';
import { Fragment } from 'react';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { SERVICES, useRefreshServerStatus, useReindexReviews, useServerStatus } from '@/api/hooks';
import { Button, ButtonRow, Divider, LoadError, Loading, Notice, Row, Screen, Section, type Tone } from '@/components/ui';
import { currentLanguage, errorCodeText, errorText } from '@/i18n';
import { usePairedSession } from '@/session/session';

/** State of the server and of what it is connected to. Only its address can be changed here. */
export default function ServerScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const session = usePairedSession();
  const status = useServerStatus();
  const refresh = useRefreshServerStatus();
  const reindex = useReindexReviews();

  if (status.isPending) return <Loading />;
  if (status.isError) return <LoadError error={status.error} onRetry={() => void status.refetch()} />;

  const { server, services, providers, options, limits } = status.data;
  return (
    <Screen refreshing={refresh.isPending} onRefresh={() => refresh.mutate()}>
      <Section title={t('server.section')} rows>
        <Row label={t('server.address')} detail={session.serverUrl} mono onPress={() => router.push('/address')} />
        <Divider />
        <Row label={t('server.version')} value={server.version} />
        <Divider />
        <Row label={t('server.database')} value={databaseName(server.database)} />
        <Divider />
        <Row label={t('server.startedAt')} value={new Date(server.startedAt).toLocaleString(currentLanguage())} />
        <Divider />
        <Row label={t('server.minAppVersion')} value={server.minAppVersion} />
      </Section>

      <Section title={t('server.services')} rows>
        {SERVICES.map((service, index) => (
          <Fragment key={service}>
            {index > 0 ? <Divider /> : null}
            <ServiceLine label={t(`services.${service}`)} status={services[service]} />
          </Fragment>
        ))}
      </Section>

      <Section title={t('server.providers')} rows>
        <ProviderLine label={t('server.providerClaude')} provider={providers.claude} />
        <Divider />
        <ProviderLine label={t('server.providerOpenai')} provider={providers.openai} />
        {/* A server older than the app does not know OpenRouter. */}
        {providers.openrouter ? (
          <>
            <Divider />
            <ProviderLine label={t('provider.openrouter')} provider={providers.openrouter} noProgram />
          </>
        ) : null}
      </Section>

      <Section title={t('server.options')} rows>
        {options.map((option, index) => (
          <Fragment key={option.id}>
            {index > 0 ? <Divider /> : null}
            <OptionLine option={option} />
          </Fragment>
        ))}
      </Section>
      {options.some((option) => option.id === 'rag' && option.enabled) ? (
        <>
          <ButtonRow>
            <Button
              title={t('server.reindex')}
              variant="secondary"
              loading={reindex.isPending}
              onPress={() => reindex.mutate()}
            />
          </ButtonRow>
          {reindex.isError ? <Notice tone="error">{errorText(t, reindex.error)}</Notice> : null}
        </>
      ) : null}

      <Section title={t('server.limits')} rows>
        <Row label={t('server.messagesToday')} value={`${limits.messagesToday} / ${limits.dailyMessageLimit}`} />
      </Section>

      <ButtonRow>
        <Button title={t('server.refresh')} variant="secondary" loading={refresh.isPending} onPress={() => refresh.mutate()} />
      </ButtonRow>
      {refresh.isError ? <Notice tone="error">{errorText(t, refresh.error)}</Notice> : null}
    </Screen>
  );
}

function databaseName(kind: Schemas['DatabaseKind']): string {
  return { sqlite: 'SQLite', postgres: 'PostgreSQL', mysql: 'MySQL' }[kind];
}

function ServiceLine({ label, status }: { label: string; status: Schemas['ServiceStatus'] }) {
  const { t } = useTranslation();
  const line: { value: string; tone: Tone; detail?: string } = !status.configured
    ? { value: t('status.notConfigured'), tone: 'warning' }
    : status.reachable
      ? {
          value: status.version ?? t('status.connected'),
          tone: 'success',
          detail: status.freeSpaceGb != null ? t('server.freeSpace', { gb: status.freeSpaceGb }) : undefined,
        }
      : {
          value: t('status.unreachable'),
          tone: 'error',
          detail: status.error ? errorCodeText(t, status.error) : undefined,
        };
  return <Row label={label} value={line.value} status={line.tone} detail={line.detail} />;
}

function ProviderLine({
  label,
  provider,
  noProgram = false,
}: {
  label: string;
  provider: Schemas['ProviderStatus'];
  /** The provider is reached directly: there is no program to say installed or not. */
  noProgram?: boolean;
}) {
  const { t } = useTranslation();
  const value = provider.connected
    ? t('server.providerConnected')
    : noProgram
      ? t('provider.notConnected')
      : provider.installed
        ? t('server.installed')
        : t('server.notInstalled');
  return (
    <Row
      label={label}
      value={value}
      status={provider.connected ? 'success' : undefined}
      detail={provider.defaultModel ?? undefined}
    />
  );
}

/** Options the app does not know yet are shown under their identifier. */
function OptionLine({ option }: { option: Schemas['ServerOption'] }) {
  const { t } = useTranslation();
  const label = option.id === 'rag' ? t('server.optionRag') : option.id;
  const { indexedReviews, pendingReviews } = option.details as { indexedReviews?: unknown; pendingReviews?: unknown };
  const details = [
    option.error ? errorCodeText(t, option.error) : null,
    option.enabled && typeof indexedReviews === 'number' ? t('server.indexedReviews', { count: indexedReviews }) : null,
    option.enabled && typeof pendingReviews === 'number' && pendingReviews > 0
      ? t('server.pendingReviews', { count: pendingReviews })
      : null,
    // Said only where the option is off: the app cannot switch it on.
    !option.enabled && option.definedBy === 'server' ? t('server.definedByServer') : null,
  ].filter((line): line is string => line !== null);
  return (
    <Row
      label={label}
      value={option.enabled ? t('server.optionEnabled') : t('server.optionDisabled')}
      status={option.error ? 'error' : option.enabled ? 'success' : undefined}
      detail={details.join(' ')}
    />
  );
}
