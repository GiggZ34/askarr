import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { usePatchSettings, useSettings } from '@/api/hooks';
import { Button, ButtonRow, Choice, Field, LoadError, Loading, Screen, Section } from '@/components/ui';
import { SaveResult } from '@/features/connections/feedback';
import { CodeSignIn } from '@/features/providers/code-sign-in';
import { ModelChoice } from '@/features/providers/model-choice';
import { ProviderStatusSection } from '@/features/providers/status-section';

type Mode = Schemas['ProviderMode'];

/** How OpenAI is connected: with the owner's ChatGPT plan, or with an API key. */
export default function OpenAiProviderScreen() {
  const settings = useSettings();
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  return <OpenAiForm stored={settings.data.openai} />;
}

function OpenAiForm({ stored }: { stored: Schemas['OpenAiView'] }) {
  const { t } = useTranslation();
  const save = usePatchSettings('openai');
  const [mode, setMode] = useState<Mode>(stored.mode ?? 'subscription');
  const [apiKey, setApiKey] = useState('');
  // Null: not touched, so the stored choice stays, even when it is "the program's own pick".
  const [model, setModel] = useState<string | null>(null);

  return (
    <Screen>
      <ProviderStatusSection provider="openai" />
      <Section>
        <Choice<Mode>
          label={t('provider.mode')}
          options={[
            { value: 'subscription', label: t('provider.chatgpt'), detail: t('provider.chatgptDetail') },
            { value: 'api_key', label: t('provider.apiKey'), detail: t('provider.apiKeyDetail') },
          ]}
          selected={mode}
          onSelect={setMode}
        />
        {mode === 'api_key' ? (
          <Field
            label={t('provider.key')}
            value={apiKey}
            onChangeText={setApiKey}
            secureTextEntry
            hint={stored.apiKey.isSet ? t('connection.apiKeyStored') : undefined}
          />
        ) : // The sign-in belongs to the mode the server runs in: after a change, save first.
        stored.mode === 'subscription' ? (
          <CodeSignIn />
        ) : null}
        <ModelChoice provider="openai" value={model ?? stored.defaultModel ?? ''} onChange={setModel} />
        <ButtonRow>
          <Button
            title={t('common.save')}
            loading={save.isPending}
            onPress={() =>
              save.mutate({ mode, ...(model !== null ? { defaultModel: model } : {}), ...(apiKey ? { apiKey } : {}) })
            }
          />
        </ButtonRow>
        <SaveResult save={save} />
      </Section>
    </Screen>
  );
}
