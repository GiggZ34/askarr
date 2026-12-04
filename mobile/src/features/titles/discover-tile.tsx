import { useTranslation } from 'react-i18next';
import { Image, Pressable, StyleSheet, Text, View } from 'react-native';

import { Icon, Star } from '@/components/icons';
import { currentLanguage } from '@/i18n';
import { formatRating } from '@/lib/format';
import { fonts, radius, useColors } from '@/theme';

import type { Title } from './media';

/**
 * A title to discover: a square picture, its name, what TMDB's viewers think of it, and
 * its state in the library. A title that is not there yet carries the button to add it.
 */
export function DiscoverTile({
  title,
  width,
  onOpen,
  onAdd,
}: {
  title: Title;
  width: number;
  onOpen: () => void;
  onAdd: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const status = title.library.status;
  const percent = title.library.progress?.percent;
  const facts = [t(`media.${title.mediaType}`), title.year ? String(title.year) : null].filter(Boolean).join(' · ');

  let badge: { text: string; background: string; color: string } | null = null;
  if (status === 'available') {
    badge = { text: t('library.available'), background: colors.successBackground, color: colors.success };
  } else if (status === 'downloading') {
    badge = {
      text: percent == null ? t('library.downloading') : t('library.downloadingPercent', { percent }),
      background: colors.surface,
      color: colors.accentText,
    };
  } else if (status === 'wanted') {
    badge = { text: t('library.wanted'), background: colors.warningBackground, color: colors.warning };
  }

  return (
    // The whole tile opens the title by touch; a screen reader gets the title and the addition as two elements.
    <Pressable accessible={false} onPress={onOpen} style={({ pressed }) => [styles.tile, { width }, pressed && styles.pressed]}>
      <View style={[styles.picture, { width, height: width, backgroundColor: colors.divider }]}>
        {title.posterUrl ? (
          <Image source={{ uri: title.posterUrl }} resizeMode="cover" style={{ width, height: width }} />
        ) : (
          <Icon name="film" color={colors.faint} size={36} strokeWidth={1.8} />
        )}
        {badge ? <Text style={[styles.badge, { backgroundColor: badge.background, color: badge.color }]}>{badge.text}</Text> : null}
        {status === 'downloading' && percent != null ? (
          <View style={[styles.bar, { backgroundColor: colors.divider }]}>
            <View style={{ width: `${percent}%`, height: 5, backgroundColor: colors.accent }} />
          </View>
        ) : null}
        {status === 'absent' ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t('library.addTitle', { title: title.title })}
            hitSlop={6}
            onPress={onAdd}
            style={({ pressed }) => [styles.add, { backgroundColor: colors.accent }, pressed && styles.pressed]}
          >
            <Icon name="add" color={colors.onAccent} size={18} strokeWidth={2.6} />
          </Pressable>
        ) : null}
      </View>
      <View style={styles.text}>
        <Text accessibilityRole="button" onPress={onOpen} numberOfLines={2} style={[styles.title, { color: colors.text }]}>
          {title.title}
        </Text>
        <View style={styles.line}>
          {title.tmdbRating == null ? null : (
            <View
              accessible
              accessibilityLabel={t('media.rating', { rating: formatRating(title.tmdbRating, currentLanguage()) })}
              style={styles.rating}
            >
              <Star color={colors.accentText} size={13} />
              <Text style={[styles.strong, { color: colors.text }]}>{formatRating(title.tmdbRating, currentLanguage())}</Text>
            </View>
          )}
          <Text numberOfLines={1} style={[styles.facts, { color: colors.muted }]}>
            {title.tmdbRating == null ? facts : `· ${facts}`}
          </Text>
        </View>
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
  add: {
    position: 'absolute',
    right: 8,
    bottom: 8,
    width: 36,
    height: 36,
    borderRadius: 18,
    alignItems: 'center',
    justifyContent: 'center',
  },
  text: { gap: 2 },
  title: { fontFamily: fonts.semibold, fontSize: 15, lineHeight: 20 },
  line: { flexDirection: 'row', alignItems: 'center', gap: 4 },
  rating: { flexDirection: 'row', alignItems: 'center', gap: 4 },
  strong: { fontFamily: fonts.semibold, fontSize: 14, lineHeight: 19 },
  facts: { flex: 1, fontFamily: fonts.regular, fontSize: 14, lineHeight: 19 },
});
