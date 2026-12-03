import { Stack, useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, FlatList, RefreshControl, StyleSheet, Text, useWindowDimensions, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { useManualRefresh } from '@/api/hooks';
import { Failure, Notice } from '@/components/ui';
import { FilterChips } from '@/features/library/filter-chips';
import { isShelfFilter, type ShelfFilter, useShelf } from '@/features/library/shelf';
import { ShelfTile, TILE_GAP, tileWidth } from '@/features/library/shelf-tile';
import { serviceFor } from '@/features/titles/media';
import { fonts, spacing, useColors } from '@/theme';

/** Every film, or every series, of the library: what "See all" opens. */
export default function LibraryListScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const { width } = useWindowDimensions();
  const params = useLocalSearchParams<{ type: string; filter?: string }>();
  const mediaType: Schemas['MediaType'] = params.type === 'tv' ? 'tv' : 'movie';
  const [filter, setFilter] = useState<ShelfFilter>(isShelfFilter(params.filter) ? params.filter : 'all');
  const shelf = useShelf(mediaType, filter);
  const { refreshing, refresh } = useManualRefresh(shelf.refetch);
  const service = serviceFor(mediaType);

  let empty;
  if (shelf.isPending) {
    empty = <ActivityIndicator color={colors.muted} style={styles.waiting} />;
  } else if (shelf.isError) {
    empty = <Failure error={shelf.error} onRetry={() => void shelf.refetch()} />;
  } else if (shelf.unread.includes(service)) {
    empty = <Notice tone="warning">{t('shelf.unread', { service: t(`services.${service}`) })}</Notice>;
  } else {
    empty = (
      <Text style={[styles.empty, { color: colors.muted }]}>{t(mediaType === 'tv' ? 'shelf.emptyTv' : 'shelf.emptyMovie')}</Text>
    );
  }

  return (
    <>
      <Stack.Screen options={{ title: t(`shelf.${mediaType}`) }} />
      <FlatList
        data={shelf.items}
        keyExtractor={(item) => `${item.mediaType}-${item.tmdbId}`}
        numColumns={2}
        columnWrapperStyle={styles.row}
        contentContainerStyle={styles.content}
        contentInsetAdjustmentBehavior="automatic"
        ListHeaderComponent={
          <View style={styles.header}>
            <FilterChips value={filter} onChange={setFilter} />
          </View>
        }
        ListEmptyComponent={empty}
        ListFooterComponent={shelf.isFetchingNextPage ? <ActivityIndicator color={colors.muted} style={styles.waiting} /> : undefined}
        renderItem={({ item }) => (
          <ShelfTile
            item={item}
            width={tileWidth(width - spacing.l * 2)}
            onOpen={() => router.push(`/title/${item.mediaType}/${item.tmdbId}`)}
          />
        )}
        onEndReached={() => {
          if (shelf.hasNextPage && !shelf.isFetchingNextPage) shelf.fetchNextPage();
        }}
        onEndReachedThreshold={0.6}
        refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} tintColor={colors.muted} />}
      />
    </>
  );
}

const styles = StyleSheet.create({
  content: { padding: spacing.l, gap: spacing.l, paddingBottom: spacing.xl * 2 },
  header: { marginBottom: spacing.xs },
  row: { gap: TILE_GAP },
  waiting: { paddingVertical: spacing.xl },
  empty: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 21 },
});
