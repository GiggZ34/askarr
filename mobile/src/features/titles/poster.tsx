import { useTranslation } from 'react-i18next';
import { Image, StyleSheet, View } from 'react-native';

import { Icon } from '@/components/icons';
import { useColors } from '@/theme';

const SIZES = {
  small: { width: 64, height: 96, borderRadius: 8 },
  /** A line of a list. */
  thumb: { width: 48, height: 72, borderRadius: 6 },
  large: { width: 112, height: 168, borderRadius: 10 },
  /** Square cover at the top of the page of a title: the poster is cut to fit. */
  cover: { width: 96, height: 96, borderRadius: 12 },
} as const;

/** Poster of a title, or a neutral frame when TMDB has none. */
export function Poster({
  title,
  posterUrl,
  size,
}: {
  title: string;
  posterUrl: string | null | undefined;
  size: keyof typeof SIZES;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const label = t('media.poster', { title });
  if (posterUrl) {
    return (
      <Image
        source={{ uri: posterUrl }}
        accessibilityLabel={label}
        style={[SIZES[size], { backgroundColor: colors.divider }]}
      />
    );
  }
  return (
    <View
      accessible
      accessibilityRole="image"
      accessibilityLabel={label}
      style={[SIZES[size], styles.empty, { backgroundColor: colors.divider }]}
    >
      <Icon name="film" color={colors.faint} size={size === 'small' || size === 'thumb' ? 24 : 32} strokeWidth={1.8} />
    </View>
  );
}

const styles = StyleSheet.create({
  empty: { alignItems: 'center', justifyContent: 'center' },
});
