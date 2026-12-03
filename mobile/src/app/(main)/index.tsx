import { Redirect, useRouter } from 'expo-router';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { SERVICES, type Service, useServerStatus, useSettings } from '@/api/hooks';
import { Button, Divider, LoadError, Loading, Notice, Row, Screen, Section } from '@/components/ui';
import { isConfigured } from '@/features/connections/configured';
import { useSession } from '@/session/session';

export default function SettingsScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const { state } = useSession();
  const settings = useSettings();
  const status = useServerStatus();

  // Just paired: the connection assistant comes first.
  if (state.status === 'paired' && state.fresh) return <Redirect href="/setup" />;
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;

  const unfinished = SERVICES.some((service) => !isConfigured(settings.data, service));
  const refresh = () => {
    void settings.refetch();
    void status.refetch();
  };

  return (
    <Screen refreshing={settings.isRefetching} onRefresh={refresh}>
      {unfinished ? (
        <Section>
          <Notice tone="warning">{t('settings.unfinished')}</Notice>
          <Button title={t('settings.resumeSetup')} variant="secondary" onPress={() => router.push('/setup')} />
        </Section>
      ) : null}
      <Section title={t('settings.connections')}>
        {SERVICES.map((service, index) => (
          <ServiceRow
            key={service}
            service={service}
            first={index === 0}
            configured={isConfigured(settings.data, service)}
            status={status.data?.services[service]}
            onPress={() => router.push({ pathname: '/connection/[service]', params: { service } })}
          />
        ))}
      </Section>
      <Section title={t('settings.more')}>
        <Row label={t('settings.general')} onPress={() => router.push('/general')} />
        <Divider />
        <Row label={t('settings.devices')} onPress={() => router.push('/devices')} />
        <Divider />
        <Row label={t('settings.server')} onPress={() => router.push('/server')} />
        <Divider />
        <Row label={t('settings.about')} onPress={() => router.push('/about')} />
      </Section>
    </Screen>
  );
}

function ServiceRow({
  service,
  first,
  configured,
  status,
  onPress,
}: {
  service: Service;
  first: boolean;
  configured: boolean;
  status: Schemas['ServiceStatus'] | undefined;
  onPress: () => void;
}) {
  const { t } = useTranslation();
  const state = !configured
    ? ({ value: t('status.notConfigured'), tone: 'warning' } as const)
    : !status
      ? ({ value: t('status.checking'), tone: 'info' } as const)
      : status.reachable
        ? ({ value: t('status.connected'), tone: 'success' } as const)
        : ({ value: t('status.unreachable'), tone: 'error' } as const);
  return (
    <>
      {first ? null : <Divider />}
      <Row label={t(`services.${service}`)} value={state.value} tone={state.tone} onPress={onPress} />
    </>
  );
}
