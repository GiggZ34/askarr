import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from 'react-native';

import { useTitleShelf } from '@/api/hooks';
import { TILE_GAP, tileWidth } from '@/features/library/shelf-tile';
import { fonts, spacing, useColors } from '@/theme';

import { DiscoverTile } from './discover-tile';
import type { Title } from './media';
import { type ShelfSpec, uniqueTitles } from './shelves';

/** One shelf of the Search tab: its name, its first tiles, and the way to the rest. */
export function DiscoverSection({
  spec,
  width,
  onOpen,
  onAdd,
  onSeeAll,
  onError,
}: {
  spec: ShelfSpec;
  /** Room for the tiles, from one margin of the page to the other. */
  width: number;
  onOpen: (title: Title) => void;
  onAdd: (title: Title) => void;
  onSeeAll: () => void;
  /** What to show when the list cannot be read. A shelf that says nothing is left out. */
  onError?: (error: unknown, retry: () => void) => React.ReactNode;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const shelf = useTitleShelf(spec.shelf, spec.type);
  const titles = uniqueTitles(shelf.data?.pages);
  const name = t(spec.name);

  if (shelf.isError) return onError ? <>{onError(shelf.error, () => void shelf.refetch())}</> : null;
  // A list TMDB has nothing for is not worth a title.
  if (!shelf.isPending && titles.length === 0) return null;

  return (
    <View style={styles.section}>
      <View style={styles.head}>
        <Text accessibilityRole="header" style={[styles.heading, { color: colors.text }]}>
          {name}
        </Text>
        {titles.length > spec.preview || shelf.hasNextPage ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t('shelf.seeAllOf', { kind: name })}
            hitSlop={10}
            onPress={onSeeAll}
            style={({ pressed }) => pressed && styles.pressed}
          >
            <Text style={[styles.seeAll, { color: colors.accentText }]}>{t('shelf.seeAll')}</Text>
          </Pressable>
        ) : null}
      </View>
      {shelf.isPending ? (
        <ActivityIndicator color={colors.muted} style={styles.waiting} />
      ) : (
        <View style={styles.grid}>
          {titles.slice(0, spec.preview).map((title) => (
            <DiscoverTile
              key={`${title.mediaType}-${title.tmdbId}`}
              title={title}
              width={tileWidth(width)}
              onOpen={() => onOpen(title)}
              onAdd={() => onAdd(title)}
            />
          ))}
        </View>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  section: { gap: spacing.m },
  head: { flexDirection: 'row', alignItems: 'baseline', justifyContent: 'space-between' },
  heading: { fontFamily: fonts.title, fontSize: 22, lineHeight: 28, letterSpacing: -0.3 },
  seeAll: { fontFamily: fonts.semibold, fontSize: 15 },
  pressed: { opacity: 0.55 },
  waiting: { paddingVertical: spacing.xl },
  grid: { flexDirection: 'row', flexWrap: 'wrap', columnGap: TILE_GAP, rowGap: spacing.l },
});
