import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { StyleSheet, Text } from 'react-native';

import type { Schemas } from '@/api/client';
import { usePatchSettings, useRefreshServerStatus, useServerStatus, useSettings } from '@/api/hooks';
import {
  Button,
  ButtonRow,
  Choice,
  Divider,
  Field,
  LoadError,
  Loading,
  Notice,
  Paragraph,
  Row,
  Screen,
  Section,
} from '@/components/ui';
import { SaveResult } from '@/features/connections/feedback';
import { errorText } from '@/i18n';
import { fonts, useColors } from '@/theme';

type Mode = Schemas['ProviderMode'];

/** To run in a terminal on the server. Askarr never asks for the credentials of a subscription. */
const LOGIN_COMMAND = 'docker compose exec -u agent askarr claude auth login';

/** How Claude is connected: with the owner's subscription, or with an API key. */
export default function ClaudeProviderScreen() {
  const settings = useSettings();
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  return <ClaudeForm stored={settings.data.claude} />;
}

function ClaudeForm({ stored }: { stored: Schemas['ClaudeView'] }) {
  const { t } = useTranslation();
  const colors = useColors();
  const status = useServerStatus();
  const check = useRefreshServerStatus();
  const save = usePatchSettings('claude');
  const [mode, setMode] = useState<Mode>(stored.mode ?? 'subscription');
  const [apiKey, setApiKey] = useState('');
  const [model, setModel] = useState(stored.defaultModel ?? '');
  const claude = status.data?.providers.claude;

  return (
    <Screen>
      <Section title={t('provider.status')} rows>
        <Row
          label={t('provider.program')}
          value={claude ? t(claude.installed ? 'provider.installed' : 'provider.notInstalled') : t('status.checking')}
          status={claude ? (claude.installed ? 'success' : 'error') : 'info'}
        />
        <Divider />
        <Row
          label={t('provider.connection')}
          value={claude ? t(claude.connected ? 'provider.connected' : 'provider.notConnected') : t('status.checking')}
          status={claude ? (claude.connected ? 'success' : 'warning') : 'info'}
        />
      </Section>
      <ButtonRow>
        <Button title={t('provider.check')} variant="secondary" loading={check.isPending} onPress={() => check.mutate()} />
      </ButtonRow>
      {check.isError ? <Notice tone="error">{errorText(t, check.error)}</Notice> : null}

      <Section>
        <Choice<Mode>
          label={t('provider.mode')}
          options={[
            { value: 'subscription', label: t('provider.subscription'), detail: t('provider.subscriptionDetail') },
            { value: 'api_key', label: t('provider.apiKey'), detail: t('provider.apiKeyDetail') },
          ]}
          selected={mode}
          onSelect={setMode}
        />
        {mode === 'subscription' ? (
          <>
            <Paragraph>{t('provider.loginIntro')}</Paragraph>
            <Text selectable style={[styles.command, { backgroundColor: colors.divider, color: colors.text }]}>
              {LOGIN_COMMAND}
            </Text>
            <Paragraph>{t('provider.loginNote')}</Paragraph>
          </>
        ) : (
          <Field
            label={t('provider.key')}
            value={apiKey}
            onChangeText={setApiKey}
            secureTextEntry
            hint={stored.apiKey.isSet ? t('connection.apiKeyStored') : undefined}
          />
        )}
        <Field label={t('provider.model')} value={model} onChangeText={setModel} placeholder="claude-opus-5-5" />
        <ButtonRow>
          <Button
            title={t('common.save')}
            loading={save.isPending}
            disabled={model.trim() === ''}
            onPress={() => save.mutate({ mode, defaultModel: model.trim(), ...(apiKey ? { apiKey } : {}) })}
          />
        </ButtonRow>
        <SaveResult save={save} />
      </Section>
    </Screen>
  );
}

const styles = StyleSheet.create({
  command: {
    fontFamily: fonts.mono,
    fontSize: 13,
    lineHeight: 19,
    borderRadius: 8,
    overflow: 'hidden',
    paddingVertical: 10,
    paddingHorizontal: 12,
  },
});
