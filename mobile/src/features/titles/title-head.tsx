import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import { Star } from '@/components/icons';
import { formatRating } from '@/lib/format';
import { fonts, spacing, useColors } from '@/theme';

import type { TitleChip } from './media';

/** The short labels under the name of a title; the anime one stands out. */
export function TitleChips({ chips }: { chips: TitleChip[] }) {
  const colors = useColors();
  return (
    <View style={styles.chips}>
      {chips.map((chip, index) => (
        <Text
          key={`${chip.label}-${index}`}
          style={[
            styles.chip,
            chip.accent
              ? { fontFamily: fonts.semibold, backgroundColor: colors.accent, borderColor: colors.accent, color: colors.onAccent }
              : { backgroundColor: colors.surface, borderColor: colors.border, color: colors.text },
          ]}
        >
          {chip.label}
        </Text>
      ))}
    </View>
  );
}

/** The TMDB rating of a title, out of 10. */
export function TmdbRating({ rating, language }: { rating: number; language: string }) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <View accessible accessibilityLabel={t('media.rating', { rating: formatRating(rating, language) })} style={styles.rating}>
      <Star color={colors.accentText} size={16} />
      <Text style={[styles.ratingValue, { color: colors.text }]}>{formatRating(rating, language)}</Text>
      <Text style={[styles.ratingSource, { color: colors.muted }]}>{t('media.ratingSource')}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  chips: { flexDirection: 'row', flexWrap: 'wrap', gap: spacing.s },
  chip: {
    borderWidth: 1,
    borderRadius: 8,
    overflow: 'hidden',
    paddingVertical: 4,
    paddingHorizontal: 10,
    fontFamily: fonts.regular,
    fontSize: 13,
  },
  rating: { flexDirection: 'row', alignItems: 'center', gap: 5 },
  ratingValue: { fontFamily: fonts.bold, fontSize: 16 },
  ratingSource: { fontFamily: fonts.regular, fontSize: 13 },
});
