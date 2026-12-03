import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { Failure, Notice } from '@/components/ui';
import { serviceFor } from '@/features/titles/media';
import { fonts, spacing, useColors } from '@/theme';

import type { Shelf, ShelfItem } from './shelf';
import { ShelfTile, TILE_GAP, tileWidth } from './shelf-tile';

/** Tiles a section shows before "See all". */
const PREVIEW = 4;

/** The films or the series of the Library tab: a count, the first tiles, and the way to the rest. */
export function ShelfSection({
  mediaType,
  shelf,
  width,
  onOpen,
  onSeeAll,
}: {
  mediaType: Schemas['MediaType'];
  shelf: Shelf;
  /** Room for the tiles, from one margin of the page to the other. */
  width: number;
  onOpen: (item: ShelfItem) => void;
  onSeeAll: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const kind = t(`shelf.${mediaType}`);
  const service = serviceFor(mediaType);
  const more = shelf.items.length > PREVIEW || shelf.hasNextPage;

  let body;
  if (shelf.isPending) {
    body = <ActivityIndicator color={colors.muted} style={styles.waiting} />;
  } else if (shelf.isError) {
    body = <Failure error={shelf.error} onRetry={() => void shelf.refetch()} />;
  } else if (shelf.unread.includes(service)) {
    body = <Notice tone="warning">{t('shelf.unread', { service: t(`services.${service}`) })}</Notice>;
  } else if (shelf.items.length === 0) {
    body = (
      <Text style={[styles.empty, { color: colors.muted }]}>{t(mediaType === 'tv' ? 'shelf.emptyTv' : 'shelf.emptyMovie')}</Text>
    );
  } else {
    body = (
      <View style={styles.grid}>
        {shelf.items.slice(0, PREVIEW).map((item) => (
          <ShelfTile key={`${item.mediaType}-${item.tmdbId}`} item={item} width={tileWidth(width)} onOpen={() => onOpen(item)} />
        ))}
      </View>
    );
  }

  return (
    <View style={styles.section}>
      <View style={styles.head}>
        <Text accessibilityRole="header" style={[styles.heading, { color: colors.text }]}>
          {kind}
          {shelf.total === null ? null : <Text style={[styles.count, { color: colors.muted }]}>{`  ${shelf.total}`}</Text>}
        </Text>
        {more ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t('shelf.seeAllOf', { kind })}
            hitSlop={10}
            onPress={onSeeAll}
            style={({ pressed }) => pressed && styles.pressed}
          >
            <Text style={[styles.seeAll, { color: colors.accentText }]}>{t('shelf.seeAll')}</Text>
          </Pressable>
        ) : null}
      </View>
      {body}
    </View>
  );
}

const styles = StyleSheet.create({
  section: { gap: spacing.m },
  head: { flexDirection: 'row', alignItems: 'baseline', justifyContent: 'space-between' },
  heading: { fontFamily: fonts.title, fontSize: 22, lineHeight: 28, letterSpacing: -0.3 },
  count: { fontFamily: fonts.regular, fontSize: 15, letterSpacing: 0 },
  seeAll: { fontFamily: fonts.semibold, fontSize: 15 },
  pressed: { opacity: 0.55 },
  waiting: { paddingVertical: spacing.xl },
  empty: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 21 },
  grid: { flexDirection: 'row', flexWrap: 'wrap', columnGap: TILE_GAP, rowGap: spacing.l },
});
