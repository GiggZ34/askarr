import { useTranslation } from 'react-i18next';

import { useServerStatus } from '@/api/hooks';
import { Divider, Paragraph, Row, Screen, Section } from '@/components/ui';
import { APP_VERSION } from '@/session/session';

export default function AboutScreen() {
  const { t } = useTranslation();
  const status = useServerStatus();
  return (
    <Screen>
      <Section rows>
        <Row label={t('about.app')} value={APP_VERSION} />
        <Divider />
        <Row label={t('about.serverVersion')} value={status.data?.server.version ?? '…'} />
        <Divider />
        <Row label={t('about.license')} value={t('about.licenseValue')} />
      </Section>
      {/* TMDB requires this notice from every application that uses its API. */}
      <Paragraph>{t('about.tmdb')}</Paragraph>
    </Screen>
  );
}
