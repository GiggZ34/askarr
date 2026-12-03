import { useRouter } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useWindowDimensions } from 'react-native';

import type { Schemas } from '@/api/client';
import { useManualRefresh } from '@/api/hooks';
import { Paragraph, Screen, Title } from '@/components/ui';
import { FilterChips } from '@/features/library/filter-chips';
import { type ShelfFilter, type ShelfItem, useShelf } from '@/features/library/shelf';
import { ShelfSection } from '@/features/library/shelf-section';
import { spacing } from '@/theme';

/** What Radarr and Sonarr hold, films then series, and what was watched elsewhere. */
export default function LibraryScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const { width } = useWindowDimensions();
  const [filter, setFilter] = useState<ShelfFilter>('all');
  const movies = useShelf('movie', filter);
  const series = useShelf('tv', filter);
  const { refreshing, refresh } = useManualRefresh(() => Promise.all([movies.refetch(), series.refetch()]));

  const open = (item: ShelfItem) => router.push(`/title/${item.mediaType}/${item.tmdbId}`);
  const seeAll = (type: Schemas['MediaType']) => router.push({ pathname: '/library/[type]', params: { type, filter } });
  // Nothing at all, and both services answered: the library itself is empty.
  const empty =
    filter === 'all' &&
    [movies, series].every((shelf) => !shelf.isPending && !shelf.isError && shelf.items.length === 0 && shelf.unread.length === 0);

  return (
    <Screen inset refreshing={refreshing} onRefresh={refresh}>
      <Title size={34}>{t('shelf.title')}</Title>
      <FilterChips value={filter} onChange={setFilter} />
      {empty ? (
        <Paragraph>{t('shelf.empty')}</Paragraph>
      ) : (
        <>
          <ShelfSection
            mediaType="movie"
            shelf={movies}
            width={width - spacing.l * 2}
            onOpen={open}
            onSeeAll={() => seeAll('movie')}
          />
          <ShelfSection
            mediaType="tv"
            shelf={series}
            width={width - spacing.l * 2}
            onOpen={open}
            onSeeAll={() => seeAll('tv')}
          />
        </>
      )}
    </Screen>
  );
}
