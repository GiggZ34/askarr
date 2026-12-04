import { Stack, useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, FlatList, RefreshControl, StyleSheet, useWindowDimensions } from 'react-native';

import { type TitleShelf, useManualRefresh, useTitleShelf } from '@/api/hooks';
import { Failure } from '@/components/ui';
import { TILE_GAP, tileWidth } from '@/features/library/shelf-tile';
import { AddSheet } from '@/features/titles/add-sheet';
import { DiscoverTile } from '@/features/titles/discover-tile';
import type { MediaType, Title } from '@/features/titles/media';
import { shelfName, uniqueTitles } from '@/features/titles/shelves';
import { spacing, useColors } from '@/theme';

const SHELVES: readonly TitleShelf[] = ['trending', 'popular', 'upcoming'];

/** A whole shelf of the Search tab: what "See all" opens. */
export default function ShelfScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const { width } = useWindowDimensions();
  const params = useLocalSearchParams<{ shelf: string; type?: string }>();
  const shelf: TitleShelf = SHELVES.find((known) => known === params.shelf) ?? 'trending';
  const type: MediaType | undefined = params.type === 'movie' || params.type === 'tv' ? params.type : undefined;
  const list = useTitleShelf(shelf, type);
  const { refreshing, refresh } = useManualRefresh(list.refetch);
  const [adding, setAdding] = useState<Title | null>(null);
  const titles = uniqueTitles(list.data?.pages);

  let empty;
  if (list.isPending) {
    empty = <ActivityIndicator color={colors.muted} style={styles.waiting} />;
  } else if (list.isError) {
    empty = <Failure error={list.error} onRetry={() => void list.refetch()} />;
  }

  return (
    <>
      <Stack.Screen options={{ title: t(shelfName(shelf, type)) }} />
      <FlatList
        style={{ backgroundColor: colors.background }}
        data={titles}
        keyExtractor={(title) => `${title.mediaType}-${title.tmdbId}`}
        numColumns={2}
        columnWrapperStyle={styles.row}
        contentContainerStyle={styles.content}
        contentInsetAdjustmentBehavior="automatic"
        ListEmptyComponent={empty}
        ListFooterComponent={list.isFetchingNextPage ? <ActivityIndicator color={colors.muted} style={styles.waiting} /> : undefined}
        renderItem={({ item }) => (
          <DiscoverTile
            title={item}
            width={tileWidth(width - spacing.l * 2)}
            onOpen={() => router.push(`/title/${item.mediaType}/${item.tmdbId}`)}
            onAdd={() => setAdding(item)}
          />
        )}
        onEndReached={() => {
          if (list.hasNextPage && !list.isFetchingNextPage) void list.fetchNextPage();
        }}
        onEndReachedThreshold={0.6}
        refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} tintColor={colors.muted} />}
      />
      <AddSheet title={adding} onClose={() => setAdding(null)} />
    </>
  );
}

const styles = StyleSheet.create({
  content: { padding: spacing.l, gap: spacing.l, paddingBottom: spacing.xl * 2 },
  row: { gap: TILE_GAP },
  waiting: { paddingVertical: spacing.xl },
});
