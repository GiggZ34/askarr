import { useRouter } from 'expo-router';
import { Fragment } from 'react';
import { useTranslation } from 'react-i18next';

import { type ProviderId, usePatchSettings, useServerStatus, useSettings } from '@/api/hooks';
import { Choice, Divider, LoadError, Loading, Notice, Row, Screen, Section } from '@/components/ui';
import { pickName, useProviders } from '@/features/providers/models';
import { errorText } from '@/i18n';

/** Which provider answers by default, and the way to each provider's own settings. */
export default function ModelsScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const settings = useSettings();
  const status = useServerStatus();
  const save = usePatchSettings('agent');
  const { providers, fallback } = useProviders();

  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;

  const connected = providers.filter((provider) => provider.connected);
  const modes = { claude: settings.data.claude.mode, openai: settings.data.openai.mode };
  const refresh = () => {
    void settings.refetch();
    void status.refetch();
  };

  return (
    <Screen refreshing={settings.isRefetching} onRefresh={refresh}>
      {connected.length > 0 ? (
        <Section title={t('models.defaultProvider')} rows>
          <Choice<ProviderId>
            bare
            label={t('models.defaultProvider')}
            options={connected.map((provider) => ({
              value: provider.provider,
              label: t(`provider.${provider.provider}`),
              detail: pickName(provider, undefined),
            }))}
            selected={fallback?.provider}
            onSelect={(provider) => save.mutate({ defaultProvider: provider })}
          />
        </Section>
      ) : null}
      {save.isError ? <Notice tone="error">{errorText(t, save.error)}</Notice> : null}
      <Section title={t('models.providers')} rows>
        {providers.map((provider, index) => (
          <Fragment key={provider.provider}>
            {index > 0 ? <Divider /> : null}
            <Row
              label={t(`provider.${provider.provider}`)}
              detail={t(modes[provider.provider] === 'api_key' ? 'provider.apiKey' : `models.plan.${provider.provider}`)}
              value={status.data ? t(provider.connected ? 'provider.connected' : 'provider.notConnected') : t('status.checking')}
              status={status.data ? (provider.connected ? 'success' : 'warning') : 'info'}
              onPress={() => router.push(`/provider/${provider.provider}`)}
            />
          </Fragment>
        ))}
      </Section>
    </Screen>
  );
}
