import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, View } from 'react-native';

import { Star } from '@/components/icons';
import { currentLanguage } from '@/i18n';
import { formatRating } from '@/lib/format';
import { fonts, radius, spacing, useColors } from '@/theme';

import { LibraryBadge } from './library-state';
import { type Title, titleMeta } from './media';
import { Poster } from './poster';

/** A title in a list: what it is, its state in the library, and the way to add it. */
export function TitleCard({ title, onOpen, onAdd }: { title: Title; onOpen: () => void; onAdd: () => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    // The whole card opens the title by touch; a screen reader gets the title and the action as two elements.
    <Pressable
      accessible={false}
      onPress={onOpen}
      style={({ pressed }) => [
        styles.card,
        { backgroundColor: colors.surface, borderColor: colors.border },
        pressed && styles.pressed,
      ]}
    >
      <Poster title={title.title} posterUrl={title.posterUrl} size="small" />
      <View style={styles.text}>
        <Text accessibilityRole="button" onPress={onOpen} style={[styles.title, { color: colors.text }]}>
          {title.title}
        </Text>
        <Text style={[styles.meta, { color: colors.muted }]}>{titleMeta(t, title)}</Text>
        {title.genres.length > 0 ? (
          <Text numberOfLines={1} style={[styles.meta, { color: colors.muted }]}>
            {title.genres.join(', ')}
          </Text>
        ) : null}
        <View style={styles.footer}>
          {title.tmdbRating == null ? (
            <View />
          ) : (
            <View
              accessible
              accessibilityLabel={t('media.rating', { rating: formatRating(title.tmdbRating, currentLanguage()) })}
              style={styles.rating}
            >
              <Star color={colors.accentText} size={14} />
              <Text style={[styles.ratingText, { color: colors.text }]}>
                {formatRating(title.tmdbRating, currentLanguage())}
              </Text>
            </View>
          )}
          {title.library.status === 'absent' ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t('library.addTitle', { title: title.title })}
              onPress={onAdd}
              style={({ pressed }) => [styles.add, { backgroundColor: colors.accent }, pressed && styles.pressed]}
            >
              <Text style={[styles.addText, { color: colors.onAccent }]}>{t('library.add')}</Text>
            </Pressable>
          ) : (
            <LibraryBadge state={title.library} />
          )}
        </View>
      </View>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  card: { flexDirection: 'row', gap: spacing.m, padding: spacing.m, borderRadius: radius.card, borderWidth: 1 },
  text: { flex: 1, gap: 3 },
  title: { fontFamily: fonts.semibold, fontSize: 16, lineHeight: 21 },
  meta: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  footer: {
    marginTop: 'auto',
    minHeight: 44,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: spacing.s,
  },
  rating: { flexDirection: 'row', alignItems: 'center', gap: 4 },
  ratingText: { fontFamily: fonts.semibold, fontSize: 14 },
  add: { height: 44, paddingHorizontal: 18, borderRadius: radius.control, alignItems: 'center', justifyContent: 'center' },
  addText: { fontFamily: fonts.semibold, fontSize: 15 },
  pressed: { opacity: 0.55 },
});
