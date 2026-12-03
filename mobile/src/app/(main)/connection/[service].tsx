import { Stack, useLocalSearchParams } from 'expo-router';
import { useTranslation } from 'react-i18next';

import { SERVICES, type Service } from '@/api/hooks';
import { Notice, Screen } from '@/components/ui';
import { ServiceForm } from '@/features/connections/service-form';

export default function ConnectionScreen() {
  const { t } = useTranslation();
  const params = useLocalSearchParams<{ service: string }>();
  const service = SERVICES.find((candidate): candidate is Service => candidate === params.service);

  if (!service) {
    return (
      <Screen>
        <Notice tone="error">{t('errors.not_found')}</Notice>
      </Screen>
    );
  }
  return (
    <Screen>
      <Stack.Screen options={{ title: t(`services.${service}`) }} />
      <ServiceForm service={service} />
    </Screen>
  );
}
