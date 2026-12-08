import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, View } from 'react-native';

import { Icon } from '@/components/icons';
import { Divider } from '@/components/ui';
import { Poster } from '@/features/titles/poster';
import { isPreordered } from '@/features/titles/upcoming';
import { UpcomingLine } from '@/features/titles/upcoming-line';
import { fonts, spacing, useColors } from '@/theme';

import type { ShelfItem } from './shelf';

/** The titles of the library still to come, the first out first. */
export function preordered(items: ShelfItem[]): ShelfItem[] {
  return items
    .filter((item) => isPreordered(item.library, item.upcoming))
    .sort((a, b) => (a.upcoming?.date ?? '').localeCompare(b.upcoming?.date ?? ''));
}

/** The titles pre-ordered, above the collection. Nothing when there is none. */
export function PreorderedSection({ items, onOpen }: { items: ShelfItem[]; onOpen: (item: ShelfItem) => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  if (items.length === 0) return null;
  return (
    <View style={styles.section}>
      <Text accessibilityRole="header" style={[styles.heading, { color: colors.text }]}>
        {t('upcoming.shelf', { count: items.length })}
      </Text>
      <View>
        {items.map((item, index) => (
          <View key={`${item.mediaType}:${item.tmdbId}`}>
            {index > 0 ? <Divider /> : null}
            <Pressable
              accessibilityRole="button"
              onPress={() => onOpen(item)}
              style={({ pressed }) => [styles.row, pressed && styles.pressed]}
            >
              <Poster title={item.title} posterUrl={item.posterUrl} size="thumb" />
              <View style={styles.text}>
                <Text style={[styles.title, { color: colors.text }]} numberOfLines={2}>
                  {item.title}
                </Text>
                {item.year ? (
                  <Text style={[styles.meta, { color: colors.muted }]}>
                    {t(`media.${item.mediaType}`)} · {item.year}
                  </Text>
                ) : null}
                {item.upcoming ? <UpcomingLine upcoming={item.upcoming} /> : null}
              </View>
              <Icon name="chevronRight" color={colors.faint} size={16} strokeWidth={2.4} />
            </Pressable>
          </View>
        ))}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  section: { gap: spacing.s },
  heading: { fontFamily: fonts.title, fontSize: 20, lineHeight: 26, letterSpacing: -0.3 },
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, paddingVertical: 10 },
  text: { flex: 1, gap: 3 },
  title: { fontFamily: fonts.semibold, fontSize: 16 },
  meta: { fontFamily: fonts.regular, fontSize: 13 },
  pressed: { opacity: 0.55 },
});
