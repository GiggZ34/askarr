import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { StyleSheet, Text } from 'react-native';

import type { Schemas } from '@/api/client';
import { usePatchSettings, useServerStatus, useSettings } from '@/api/hooks';
import { Button, ButtonRow, Choice, Field, LoadError, Loading, Paragraph, Screen, Section } from '@/components/ui';
import { SaveResult } from '@/features/connections/feedback';
import { ModelChoice } from '@/features/providers/model-choice';
import { ProviderStatusSection } from '@/features/providers/status-section';
import { fonts, useColors } from '@/theme';

type Mode = Schemas['ProviderMode'];

/**
 * To run in a terminal on the server. Anthropic does not let another application offer
 * the sign-in of a subscription: Askarr only shows the command.
 */
const LOGIN_COMMAND = 'docker compose exec -u agent askarr claude auth login';
/**
 * The image does not carry Claude Code: this fetches it from Anthropic, once, whatever
 * the way of paying.
 */
const INSTALL_COMMAND = 'docker compose exec -u agent askarr install-claude';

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
  const save = usePatchSettings('claude');
  const status = useServerStatus();
  // Known to be missing, not merely unknown yet.
  const missing = status.data?.providers.claude.installed === false;
  const [mode, setMode] = useState<Mode>(stored.mode ?? 'subscription');
  const [apiKey, setApiKey] = useState('');
  const [model, setModel] = useState(stored.defaultModel ?? '');

  return (
    <Screen>
      <ProviderStatusSection provider="claude" />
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
        {missing ? (
          <>
            <Paragraph>{t('provider.installIntro')}</Paragraph>
            <Text selectable style={[styles.command, { backgroundColor: colors.divider, color: colors.text }]}>
              {INSTALL_COMMAND}
            </Text>
          </>
        ) : null}
        {mode === 'subscription' ? (
          <>
            <Paragraph>{t(missing ? 'provider.loginAfterInstall' : 'provider.loginIntro')}</Paragraph>
            <Text selectable style={[styles.command, { backgroundColor: colors.divider, color: colors.text }]}>
              {LOGIN_COMMAND}
            </Text>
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
        <ModelChoice provider="claude" value={model} onChange={setModel} />
        <ButtonRow>
          <Button
            title={t('common.save')}
            loading={save.isPending}
            disabled={model === ''}
            onPress={() => save.mutate({ mode, defaultModel: model, ...(apiKey ? { apiKey } : {}) })}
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
