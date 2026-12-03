import { useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { SERVICES, usePatchSettings, useSettings } from '@/api/hooks';
import { Button, Notice, Paragraph, Screen, Section } from '@/components/ui';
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
        <Section>
          <Notice tone="success">{t('setup.finishedTitle')}</Notice>
          <Paragraph>{t('setup.finishedBody')}</Paragraph>
          <Button title={t('setup.open')} onPress={() => router.replace('/')} />
        </Section>
      </Screen>
    );
  }

  const configured = settings.data ? isConfigured(settings.data, service) : false;
  return (
    <Screen>
      <Section title={t('setup.step', { current: step + 1, total: SERVICES.length })}>
        <Notice>{`${t(`services.${service}`)} — ${t(`setup.intro.${service}`)}`}</Notice>
      </Section>
      <ServiceForm key={service} service={service} />
      <Button
        title={configured ? t('common.continue') : t('common.skip')}
        variant={configured ? 'primary' : 'secondary'}
        onPress={() => setStep(step + 1)}
      />
    </Screen>
  );
}
