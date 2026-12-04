import { useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { View } from 'react-native';

import { type Service, usePatchSettings, useServerStatus, useSettings } from '@/api/hooks';
import { Button, ButtonRow, LoadError, Loading, Notice, Paragraph, Screen, StepBar, Title } from '@/components/ui';
import { isConfigured, isNewServer, servicesToSetUp } from '@/features/connections/configured';
import { ServiceForm } from '@/features/connections/service-form';
import { currentLanguage } from '@/i18n';
import { useSession } from '@/session/session';

/**
 * Walks through the connections that are missing after pairing. Every step can be
 * skipped. A phone paired with a server already in working order sees none of it.
 */
export default function SetupScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const { state, acknowledgePairing } = useSession();
  const settings = useSettings();
  const status = useServerStatus();
  const saveGeneral = usePatchSettings('general');
  const [step, setStep] = useState(0);
  // Decided once, when the server has said how its services are: a service set during
  // the assistant keeps its step until the person moves on.
  const [steps, setSteps] = useState<Service[] | null>(null);
  const fresh = state.status === 'paired' && state.fresh;

  useEffect(() => {
    if (steps !== null || !settings.data || !status.data) return;
    const missing = servicesToSetUp(settings.data, status.data.services);
    setSteps(missing);
    if (!fresh) return;
    // The very first phone of a server: the assistant answers in its language. A phone
    // added later leaves the language of the server alone.
    if (isNewServer(settings.data)) saveGeneral.mutate({ language: currentLanguage() });
    acknowledgePairing();
    // Nothing is missing: straight to the app.
    if (missing.length === 0) router.replace('/');
  }, [steps, settings.data, status.data, fresh]); // eslint-disable-line react-hooks/exhaustive-deps

  if (steps === null) {
    const failed = settings.error ?? status.error;
    if (!failed) return <Loading />;
    return (
      <LoadError
        error={failed}
        onRetry={() => {
          void settings.refetch();
          void status.refetch();
        }}
      />
    );
  }

  const service = steps[step];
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
      <StepBar current={step + 1} total={steps.length} label={t('setup.step', { current: step + 1, total: steps.length })} />
      <View style={{ gap: 6 }}>
        <Title size={28}>{t(`services.${service}`)}</Title>
        <Paragraph>{t(`setup.intro.${service}`)}</Paragraph>
      </View>
      <ServiceForm key={service} service={service} />
      {settings.isError ? <Notice tone="error">{t('errors.server_unreachable')}</Notice> : null}
    </Screen>
  );
}
