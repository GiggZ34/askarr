import { useTranslation } from 'react-i18next';

import { type ProviderId, useRefreshServerStatus, useServerStatus } from '@/api/hooks';
import { Button, ButtonRow, Divider, Notice, Row, Section } from '@/components/ui';
import { errorText } from '@/i18n';

/** Whether the provider's program is there and connected, with a way to ask again. */
export function ProviderStatusSection({ provider }: { provider: ProviderId }) {
  const { t } = useTranslation();
  const status = useServerStatus();
  const check = useRefreshServerStatus();
  const state = status.data?.providers[provider];
  return (
    <>
      <Section title={t('provider.status')} rows>
        <Row
          label={t('provider.program')}
          value={state ? t(state.installed ? 'provider.installed' : 'provider.notInstalled') : t('status.checking')}
          status={state ? (state.installed ? 'success' : 'error') : 'info'}
        />
        <Divider />
        <Row
          label={t('provider.connection')}
          value={state ? t(state.connected ? 'provider.connected' : 'provider.notConnected') : t('status.checking')}
          status={state ? (state.connected ? 'success' : 'warning') : 'info'}
        />
      </Section>
      <ButtonRow>
        <Button title={t('provider.check')} variant="secondary" loading={check.isPending} onPress={() => check.mutate()} />
      </ButtonRow>
      {check.isError ? <Notice tone="error">{errorText(t, check.error)}</Notice> : null}
    </>
  );
}
