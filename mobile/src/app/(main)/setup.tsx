import { useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { View } from 'react-native';

import { SERVICES, usePatchSettings, useSettings } from '@/api/hooks';
import { Button, ButtonRow, Notice, Paragraph, Screen, Section, StepBar, Title } from '@/components/ui';
import { isConfigured } from '@/features/connections/configured';
import { ServiceForm } from '@/features/connections/service-form';
import { currentLanguage } from '@/i18n';
import { useSession } from '@/session/session';

/** Walks through the connections after pairing. Every step can be skipped. */
export default function SetupScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const { state, acknowledgePairing } = useSession();
  const settings = useSettings();
  const saveGeneral = usePatchSettings('general');
  const [step, setStep] = useState(0);
  const fresh = state.status === 'paired' && state.fresh;

  // First run on this server: the assistant answers in the language of the phone.
  useEffect(() => {
    if (!fresh) return;
    saveGeneral.mutate({ language: currentLanguage() });
    acknowledgePairing();
  }, [fresh]); // eslint-disable-line react-hooks/exhaustive-deps

  const service = SERVICES[step];
  if (!service) {
    return (
      <Screen>
        <Title size={28}>{t('setup.finishedTitle')}</Title>
        <Paragraph>{t('setup.finishedBody')}</Paragraph>
        <ButtonRow>
          <Button title={t('setup.open')} onPress={() => router.replace('/search')} />
        </ButtonRow>
      </Screen>
    );
  }

  const configured = settings.data ? isConfigured(settings.data, service) : false;
  const next = () => setStep(step + 1);
  return (
    <Screen
      footer={
        <ButtonRow>
          <Button title={t('common.skip')} variant="ghost" onPress={next} />
          <Button title={t('common.continue')} disabled={!configured} onPress={next} />
        </ButtonRow>
      }
    >
      <StepBar current={step + 1} total={SERVICES.length} label={t('setup.step', { current: step + 1, total: SERVICES.length })} />
      <View style={{ gap: 6 }}>
        <Title size={28}>{t(`services.${service}`)}</Title>
        <Paragraph>{t(`setup.intro.${service}`)}</Paragraph>
      </View>
      <ServiceForm key={service} service={service} />
      {settings.isError ? <Notice tone="error">{t('errors.server_unreachable')}</Notice> : null}
    </Screen>
  );
}
