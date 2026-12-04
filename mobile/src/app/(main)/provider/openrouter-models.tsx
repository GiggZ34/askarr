import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { FlatList, Pressable, StyleSheet, Text, TextInput, View } from 'react-native';

import { usePatchSettings, useProviderCatalogue, useSettings } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { LoadError, Loading, Notice, Paragraph } from '@/components/ui';
import { type Model, priceText, searchModels, splitMaker } from '@/features/providers/models';
import { errorText } from '@/i18n';
import { fonts, radius, spacing, useColors } from '@/theme';

/** OpenRouter's models that can use Askarr's tools: tap one to keep it, or to let it go. */
export default function OpenRouterModelsScreen() {
  const { t, i18n } = useTranslation();
  const colors = useColors();
  const settings = useSettings();
  const catalogue = useProviderCatalogue('openrouter');
  const save = usePatchSettings('openrouter');
  const [query, setQuery] = useState('');
  const found = useMemo(() => searchModels(catalogue.data?.items ?? [], query), [catalogue.data, query]);

  if (settings.isPending || catalogue.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  if (catalogue.isError) return <LoadError error={catalogue.error} onRetry={() => void catalogue.refetch()} />;

  const kept = settings.data.openrouter?.models ?? [];
  const toggle = (model: Model) =>
    save.mutate({ models: kept.includes(model.id) ? kept.filter((id) => id !== model.id) : [...kept, model.id] });

  return (
    <FlatList
      style={{ backgroundColor: colors.background }}
      data={found}
      keyExtractor={(model) => model.id}
      contentContainerStyle={styles.content}
      contentInsetAdjustmentBehavior="automatic"
      keyboardShouldPersistTaps="handled"
      keyboardDismissMode="on-drag"
      automaticallyAdjustKeyboardInsets
      initialNumToRender={14}
      ListHeaderComponent={
        <View style={styles.header}>
          <View style={[styles.field, { backgroundColor: colors.field, borderColor: colors.border }]}>
            <Icon name="search" color={colors.muted} strokeWidth={2.2} />
            <TextInput
              accessibilityLabel={t('openrouter.search')}
              placeholder={t('openrouter.search')}
              placeholderTextColor={colors.faint}
              value={query}
              onChangeText={setQuery}
              autoCapitalize="none"
              autoCorrect={false}
              returnKeyType="search"
              maxLength={80}
              style={[styles.input, { color: colors.text }]}
            />
            {query === '' ? null : (
              <Pressable
                accessibilityRole="button"
                accessibilityLabel={t('search.clear')}
                hitSlop={12}
                onPress={() => setQuery('')}
              >
                <Icon name="cross" color={colors.muted} size={18} strokeWidth={2.2} />
              </Pressable>
            )}
          </View>
          {save.isError ? <Notice tone="error">{errorText(t, save.error)}</Notice> : null}
          <Text accessibilityRole="header" style={[styles.title, { color: colors.muted }]}>
            {t(query.trim() === '' ? 'openrouter.mostUsed' : 'openrouter.results').toUpperCase()}
          </Text>
        </View>
      }
      ListEmptyComponent={<Paragraph>{t('openrouter.noResult', { query: query.trim() })}</Paragraph>}
      ListFooterComponent={
        <View style={styles.footer}>
          <Paragraph>{t('openrouter.toolsOnly')}</Paragraph>
        </View>
      }
      renderItem={({ item, index }) => {
        const added = kept.includes(item.id);
        const { maker, name } = splitMaker(item.name);
        const price = priceText(t, item, i18n.language) ?? t('openrouter.variablePrice');
        const detail = [maker, price].filter(Boolean).join(' · ');
        return (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t(added ? 'openrouter.added' : 'openrouter.add', { name })}
            onPress={() => toggle(item)}
            style={({ pressed }) => [
              styles.row,
              { backgroundColor: colors.surface, borderColor: colors.border },
              index === 0 && styles.first,
              index === found.length - 1 && styles.last,
              index > 0 && { borderTopColor: colors.divider },
              pressed && styles.pressed,
            ]}
          >
            <View style={styles.text}>
              <Text style={[styles.name, { color: colors.text }]}>{name}</Text>
              {detail ? <Text style={[styles.detail, { color: colors.muted }]}>{detail}</Text> : null}
            </View>
            <Icon
              name={added ? 'tick' : 'add'}
              color={added ? colors.success : colors.accentText}
              size={20}
              strokeWidth={2.4}
            />
          </Pressable>
        );
      }}
    />
  );
}

const styles = StyleSheet.create({
  content: { padding: spacing.l, paddingBottom: spacing.xl },
  header: { gap: spacing.m, marginBottom: spacing.s },
  field: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 10,
    height: 48,
    borderWidth: 1,
    borderRadius: radius.card,
    paddingHorizontal: 14,
  },
  input: { flex: 1, height: 46, padding: 0, fontFamily: fonts.regular, fontSize: 16 },
  title: { fontFamily: fonts.semibold, fontSize: 12, letterSpacing: 0.8, marginLeft: 4 },
  row: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: spacing.m,
    minHeight: 60,
    paddingVertical: 6,
    paddingHorizontal: spacing.l,
    borderLeftWidth: 1,
    borderRightWidth: 1,
    borderTopWidth: 1,
  },
  first: { borderTopLeftRadius: radius.card, borderTopRightRadius: radius.card },
  last: { borderBottomWidth: 1, borderBottomLeftRadius: radius.card, borderBottomRightRadius: radius.card },
  text: { flex: 1, gap: 1 },
  name: { fontFamily: fonts.semibold, fontSize: 16 },
  detail: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  footer: { marginTop: spacing.m },
  pressed: { opacity: 0.55 },
});
