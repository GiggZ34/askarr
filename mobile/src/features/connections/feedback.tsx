import { useTranslation } from 'react-i18next';

import type { Schemas } from '@/api/client';
import { Notice } from '@/components/ui';
import { errorCodeText, errorText } from '@/i18n';

type Outcome<T> = { data?: T; error: unknown; isError: boolean; isSuccess: boolean };

/** What a connection test found. A service that refuses or stays silent is a result, not a crash. */
export function TestResult({ test }: { test: Outcome<Schemas['ConnectionTest']> }) {
  const { t } = useTranslation();
  if (test.isError) return <Notice tone="error">{errorText(t, test.error)}</Notice>;
  if (!test.isSuccess || !test.data) return null;
  if (!test.data.ok) return <Notice tone="error">{errorCodeText(t, test.data.error ?? 'unknown_failure')}</Notice>;
  return (
    <Notice tone="success">
      {test.data.version ? t('connection.testOkVersion', { version: test.data.version }) : t('connection.testOk')}
    </Notice>
  );
}

/** Whether the last save went through. */
export function SaveResult({ save }: { save: Outcome<unknown> }) {
  const { t } = useTranslation();
  if (save.isError) return <Notice tone="error">{errorText(t, save.error)}</Notice>;
  if (save.isSuccess) return <Notice tone="success">{t('common.saved')}</Notice>;
  return null;
}
