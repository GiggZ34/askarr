import { useTranslation } from 'react-i18next';
import { ActivityIndicator } from 'react-native';

import { type ProviderId, useProviderModels } from '@/api/hooks';
import { Choice, Notice } from '@/components/ui';
import { errorText } from '@/i18n';
import { useColors } from '@/theme';

import { findModel, modelDetail } from './models';

/**
 * The default model of a provider, among those it offers. With an empty `value`, the
 * one the provider picks itself is shown as chosen.
 */
export function ModelChoice({
  provider,
  value,
  onChange,
}: {
  provider: ProviderId;
  value: string;
  onChange: (model: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const colors = useColors();
  const models = useProviderModels(provider);
  if (models.isPending) return <ActivityIndicator color={colors.muted} />;
  if (models.isError) return <Notice tone="error">{errorText(t, models.error)}</Notice>;
  const items = models.data.items;
  // A model set by hand on the server that the provider no longer lists stays selectable.
  const listed = !value || items.some((model) => model.id === value) ? items : [...items, { id: value, name: value, isDefault: false }];
  return (
    <Choice
      label={t('provider.model')}
      options={listed.map((model) => ({ value: model.id, label: model.name, detail: modelDetail(t, model, i18n.language) }))}
      selected={findModel(listed, value)?.id}
      onSelect={onChange}
    />
  );
}
