import { useTranslation } from 'react-i18next';
import { Image, Pressable, StyleSheet, Text, View } from 'react-native';

import { Icon, ratingIcon } from '@/components/icons';
import { useStepLine, useToneColor } from '@/features/titles/library-state';
import { isPreordered, shortDay } from '@/features/titles/upcoming';
import { currentLanguage } from '@/i18n';
import { fonts, radius, useColors } from '@/theme';

import type { ShelfItem } from './shelf';

/** Space between two tiles, across and down. */
export const TILE_GAP = 12;

/** Width of a tile when two stand side by side in `available` points. */
export function tileWidth(available: number): number {
  return Math.floor((available - TILE_GAP) / 2);
}

/** A title of the library: a square picture, its name, and where the person stands with it. */
export function ShelfTile({ item, width, onOpen }: { item: ShelfItem; width: number; onOpen: () => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  const tv = item.mediaType === 'tv';
  const percent = item.library?.progress?.percent;
  const year = item.year ? ` · ${item.year}` : '';
  // On its way to the library: its step comes before what the person thinks of it.
  const step = useStepLine(item.library);
  const stepColor = useToneColor(step?.look.tone ?? 'accent');

  let line;
  // Added before it is out: when it comes out, not the search.
  if (isPreordered(item.library, item.upcoming) && item.upcoming) {
    line = (
      <Text numberOfLines={1} style={[styles.line, { color: colors.accentText }]}>
        {t('upcoming.preordered')}
        <Text style={{ color: colors.muted }}> · {shortDay(item.upcoming.date, currentLanguage())}</Text>
      </Text>
    );
  } else if (step) {
    line = (
      <Text numberOfLines={1} style={[styles.line, { color: stepColor }]}>
        {step.text}
        <Text style={{ color: colors.muted }}>{year}</Text>
      </Text>
    );
  } else if (item.rating !== null) {
    line = (
      <View accessible accessibilityLabel={t('shelf.myRating', { rating: item.rating })} style={styles.rating}>
        <Icon name={ratingIcon(item.rating)} color={colors.accentText} size={16} />
        <Text numberOfLines={1} style={[styles.line, styles.strong, { color: colors.text }]}>
          {item.rating}
          <Text style={[styles.plain, { color: colors.muted }]}>{year}</Text>
        </Text>
      </View>
    );
  } else if (item.watchStatus !== null) {
    line = (
      <Text numberOfLines={1} style={[styles.line, styles.strong, { color: colors.accentText }]}>
        {t('shelf.rate')}
        <Text style={[styles.plain, { color: colors.muted }]}>{year}</Text>
      </Text>
    );
  } else {
    line = (
      <Text numberOfLines={1} style={[styles.line, { color: colors.muted }]}>
        {t(tv ? 'shelf.notWatchedTv' : 'shelf.notWatchedMovie')}
        {year}
      </Text>
    );
  }

  return (
    <Pressable
      accessibilityRole="button"
      onPress={onOpen}
      style={({ pressed }) => [styles.tile, { width }, pressed && styles.pressed]}
    >
      <View style={[styles.picture, { width, height: width, backgroundColor: colors.divider }]}>
        {item.posterUrl ? (
          <Image source={{ uri: item.posterUrl }} resizeMode="cover" style={{ width, height: width }} />
        ) : (
          <Icon name="film" color={colors.faint} size={36} strokeWidth={1.8} />
        )}
        {item.watchStatus === 'watched' ? (
          <Text style={[styles.badge, { backgroundColor: colors.successBackground, color: colors.success }]}>
            {t(tv ? 'shelf.watchedTv' : 'shelf.watchedMovie')}
          </Text>
        ) : null}
        {item.watchStatus === 'in_progress' ? (
          <Text style={[styles.badge, { backgroundColor: colors.surface, color: colors.accentText }]}>
            {t('shelf.inProgress')}
          </Text>
        ) : null}
        {step?.look.bar && percent != null ? (
          <View style={[styles.bar, { backgroundColor: colors.divider }]}>
            <View style={{ width: `${percent}%`, height: 5, backgroundColor: step.look.still ? colors.faint : colors.accent }} />
          </View>
        ) : null}
      </View>
      <View style={styles.text}>
        <Text numberOfLines={2} style={[styles.title, { color: colors.text }]}>
          {item.title}
        </Text>
        {line}
      </View>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  tile: { gap: 8 },
  pressed: { opacity: 0.6 },
  picture: { borderRadius: radius.card, overflow: 'hidden', alignItems: 'center', justifyContent: 'center' },
  badge: {
    position: 'absolute',
    left: 8,
    top: 8,
    borderRadius: 6,
    overflow: 'hidden',
    paddingVertical: 3,
    paddingHorizontal: 8,
    fontFamily: fonts.semibold,
    fontSize: 12,
  },
  bar: { position: 'absolute', left: 0, right: 0, bottom: 0, height: 5 },
  text: { gap: 2 },
  title: { fontFamily: fonts.semibold, fontSize: 15, lineHeight: 20 },
  rating: { flexDirection: 'row', alignItems: 'center', gap: 5 },
  line: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 19 },
  strong: { fontFamily: fonts.semibold },
  plain: { fontFamily: fonts.regular },
});
