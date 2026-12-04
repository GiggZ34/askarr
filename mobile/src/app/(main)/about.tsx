import { useTranslation } from 'react-i18next';

import { useServerStatus } from '@/api/hooks';
import { TmdbLogo } from '@/components/tmdb-logo';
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
      {/* TMDB requires its logo and this notice from every application that uses its API. */}
      <TmdbLogo />
      <Paragraph>{t('about.tmdb')}</Paragraph>
    </Screen>
  );
}
