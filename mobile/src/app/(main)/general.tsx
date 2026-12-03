import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { usePatchSettings, useSettings } from '@/api/hooks';
import { Button, Choice, Field, LoadError, Loading, Screen, Section } from '@/components/ui';
import { SaveResult } from '@/features/connections/feedback';
import { type Language, currentLanguage, setLanguage } from '@/i18n';

export default function GeneralScreen() {
  const settings = useSettings();
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  return <GeneralFields stored={settings.data.general} />;
}

function GeneralFields({ stored }: { stored: Schemas['GeneralSettings'] }) {
  const { t } = useTranslation();
  const save = usePatchSettings('general');
  const [dailyLimit, setDailyLimit] = useState(String(stored.dailyMessageLimit ?? 50));
  const [retention, setRetention] = useState(String(stored.conversationRetentionDays ?? 90));
  const limit = Number.parseInt(dailyLimit, 10);
  const days = Number.parseInt(retention, 10);

  // One choice drives both the app's texts and the language the assistant answers in.
  const chooseLanguage = (language: Language) => {
    void setLanguage(language);
    save.mutate({ language });
  };

  return (
    <Screen>
      <Section footer={t('general.languageHint')}>
        <Choice
          label={t('general.language')}
          options={[
            { value: 'fr', label: t('general.french') },
            { value: 'en', label: t('general.english') },
          ]}
          selected={currentLanguage()}
          onSelect={chooseLanguage}
        />
      </Section>
      <Section>
        <Field
          label={t('general.dailyLimit')}
          value={dailyLimit}
          onChangeText={setDailyLimit}
          keyboardType="number-pad"
          hint={t('general.dailyLimitHint')}
        />
        <Field
          label={t('general.retention')}
          value={retention}
          onChangeText={setRetention}
          keyboardType="number-pad"
          hint={t('general.retentionHint')}
        />
        <Button
          title={t('common.save')}
          loading={save.isPending}
          disabled={Number.isNaN(limit) || Number.isNaN(days)}
          onPress={() => save.mutate({ dailyMessageLimit: limit, conversationRetentionDays: days })}
        />
        <SaveResult save={save} />
      </Section>
    </Screen>
  );
}
