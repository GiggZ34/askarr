import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { SERVICES, useRefreshServerStatus, useServerStatus } from '@/api/hooks';
import { Divider, LoadError, Loading, Notice, Row, Screen, Section } from '@/components/ui';
import { currentLanguage, errorCodeText, errorText } from '@/i18n';

/** State of the server and of what it is connected to. Read-only. */
export default function ServerScreen() {
  const { t } = useTranslation();
  const status = useServerStatus();
  const refresh = useRefreshServerStatus();

  if (status.isPending) return <Loading />;
  if (status.isError) return <LoadError error={status.error} onRetry={() => void status.refetch()} />;

  const { server, services, providers, options, limits } = status.data;
  return (
    <Screen refreshing={refresh.isPending} onRefresh={() => refresh.mutate()}>
      {refresh.isError ? <Notice tone="error">{errorText(t, refresh.error)}</Notice> : null}
      <Section title={t('server.section')}>
        <Row label={t('server.version')} value={server.version} />
        <Divider />
        <Row label={t('server.database')} value={databaseName(server.database)} />
        <Divider />
        <Row label={t('server.startedAt')} value={new Date(server.startedAt).toLocaleString(currentLanguage())} />
        <Divider />
        <Row label={t('server.minAppVersion')} value={server.minAppVersion} />
      </Section>

      <Section title={t('server.services')}>
        {SERVICES.map((service, index) => (
          <ServiceLine key={service} label={t(`services.${service}`)} status={services[service]} first={index === 0} />
        ))}
      </Section>

      <Section title={t('server.providers')}>
        <ProviderLine label={t('server.providerClaude')} provider={providers.claude} />
        <Divider />
        <ProviderLine label={t('server.providerOpenai')} provider={providers.openai} />
      </Section>

      <Section title={t('server.options')}>
        {options.map((option, index) => (
          <OptionLine key={option.id} option={option} first={index === 0} />
        ))}
      </Section>

      <Section title={t('server.limits')}>
        <Row label={t('server.messagesToday')} value={`${limits.messagesToday} / ${limits.dailyMessageLimit}`} />
      </Section>
    </Screen>
  );
}

function databaseName(kind: Schemas['DatabaseKind']): string {
  return { sqlite: 'SQLite', postgres: 'PostgreSQL', mysql: 'MySQL' }[kind];
}

function ServiceLine({ label, status, first }: { label: string; status: Schemas['ServiceStatus']; first: boolean }) {
  const { t } = useTranslation();
  const line = !status.configured
    ? ({ value: t('status.notConfigured'), tone: 'warning', detail: undefined } as const)
    : status.reachable
      ? ({
          value: status.version ?? t('status.connected'),
          tone: 'success',
          detail: status.freeSpaceGb != null ? t('server.freeSpace', { gb: status.freeSpaceGb }) : undefined,
        } as const)
      : ({
          value: t('status.unreachable'),
          tone: 'error',
          detail: status.error ? errorCodeText(t, status.error) : undefined,
        } as const);
  return (
    <>
      {first ? null : <Divider />}
      <Row label={label} value={line.value} tone={line.tone} detail={line.detail} />
    </>
  );
}

function ProviderLine({ label, provider }: { label: string; provider: Schemas['ProviderStatus'] }) {
  const { t } = useTranslation();
  const value = !provider.installed
    ? t('server.notInstalled')
    : provider.connected
      ? t('server.providerConnected')
      : t('server.installed');
  return (
    <Row
      label={label}
      value={value}
      tone={provider.connected ? 'success' : 'info'}
      detail={provider.defaultModel ?? undefined}
    />
  );
}

/** Options the app does not know yet are shown under their identifier. */
function OptionLine({ option, first }: { option: Schemas['ServerOption']; first: boolean }) {
  const { t } = useTranslation();
  const label = option.id === 'rag' ? t('server.optionRag') : option.id;
  const details = [
    option.error ? errorCodeText(t, option.error) : null,
    option.definedBy === 'server' ? t('server.definedByServer') : null,
  ].filter((line): line is string => line !== null);
  return (
    <>
      {first ? null : <Divider />}
      <Row
        label={label}
        value={option.enabled ? t('server.optionEnabled') : t('server.optionDisabled')}
        tone={option.error ? 'error' : option.enabled ? 'success' : 'info'}
        detail={details.join(' ')}
      />
    </>
  );
}
