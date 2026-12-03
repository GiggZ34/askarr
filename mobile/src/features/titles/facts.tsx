import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { currentLanguage } from '@/i18n';
import { formatDay } from '@/lib/format';
import { countryName, languageName } from '@/lib/regions';
import { fonts, radius, spacing, useColors } from '@/theme';

/** What is known of a title, one fact per line. A fact TMDB does not have is left out. */
export function Facts({ title }: { title: Schemas['TitleDetail'] }) {
  const { t } = useTranslation();
  const colors = useColors();
  const language = currentLanguage();
  const original = title.originalTitle && title.originalTitle !== title.title ? title.originalTitle : null;
  const facts: [label: string, value: string | null][] = [
    [t('media.released'), title.releaseDate ? formatDay(title.releaseDate, language) : null],
    [t(title.mediaType === 'tv' ? 'media.creators' : 'media.directors'), title.directors.join(', ') || null],
    [t('media.genres'), title.genres.join(', ') || null],
    [t('media.originalTitle'), original],
    [t('media.countries'), title.countries.map((code) => countryName(code, language)).join(', ') || null],
    [t('media.originalLanguage'), title.originalLanguage ? languageName(title.originalLanguage, language) : null],
  ];
  const known = facts.filter((fact): fact is [string, string] => fact[1] !== null);
  if (known.length === 0) return null;
  return (
    <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>
      {known.map(([label, value], index) => (
        <View key={label} style={[styles.row, index > 0 && { borderTopWidth: 1, borderTopColor: colors.divider }]}>
          <Text style={[styles.label, { color: colors.muted }]}>{label}</Text>
          <Text style={[styles.value, { color: colors.text }]}>{value}</Text>
        </View>
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderWidth: 1, borderRadius: radius.card, paddingHorizontal: spacing.l },
  row: { flexDirection: 'row', justifyContent: 'space-between', gap: spacing.l, paddingVertical: 13 },
  label: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 20 },
  value: { flex: 1, fontFamily: fonts.regular, fontSize: 15, lineHeight: 20, textAlign: 'right' },
});
