import { useMemo } from 'react';

import type { Schemas } from '@/api/client';
import { type LibraryFilter, useElsewhere, useLibrary } from '@/api/hooks';

/** What the Library tab can show: the library narrowed one way, or what was watched elsewhere. */
export type ShelfFilter = LibraryFilter | 'elsewhere';

export const SHELF_FILTERS: readonly ShelfFilter[] = ['all', 'unwatched', 'watched', 'unrated', 'elsewhere'];

export function isShelfFilter(value: unknown): value is ShelfFilter {
  return SHELF_FILTERS.some((filter) => filter === value);
}

/** One tile of the Library tab, whichever list it comes from. */
export type ShelfItem = {
  mediaType: Schemas['MediaType'];
  tmdbId: number;
  title: string;
  year: number | null;
  posterUrl: string | null;
  /** Absent for a title watched elsewhere: the library does not hold it. */
  library: Schemas['LibraryState'] | null;
  rating: number | null;
  /** Absent: not watched yet. */
  watchStatus: Schemas['WatchStatus'] | null;
  /** Still to come: when and where it comes out. */
  upcoming: Schemas['Upcoming'] | null;
};

function ofLibrary(entry: Schemas['LibraryEntry']): ShelfItem {
  return {
    mediaType: entry.mediaType,
    tmdbId: entry.tmdbId,
    title: entry.title,
    year: entry.year ?? null,
    posterUrl: entry.posterUrl ?? null,
    library: entry.library,
    rating: entry.fiche?.rating ?? null,
    watchStatus: entry.fiche?.watchStatus ?? null,
    upcoming: entry.upcoming ?? null,
  };
}

function ofFiche(fiche: Schemas['Fiche']): ShelfItem {
  return {
    mediaType: fiche.title.mediaType,
    tmdbId: fiche.title.tmdbId,
    title: fiche.title.title,
    year: fiche.title.year ?? null,
    posterUrl: fiche.title.posterUrl ?? null,
    library: null,
    rating: fiche.rating ?? null,
    watchStatus: fiche.watchStatus,
    upcoming: fiche.title.upcoming ?? null,
  };
}

/**
 * The films or the series of one filter, page after page. `total` is unknown while the
 * list loads, and for what was watched elsewhere once it runs over one page.
 */
export function useShelf(mediaType: Schemas['MediaType'], filter: ShelfFilter) {
  const elsewhere = filter === 'elsewhere';
  const library = useLibrary(mediaType, elsewhere ? 'all' : filter, !elsewhere);
  const fiches = useElsewhere(mediaType, elsewhere);

  const items = useMemo(
    () =>
      elsewhere
        ? (fiches.data?.pages.flatMap((page) => page.items.map(ofFiche)) ?? [])
        : (library.data?.pages.flatMap((page) => page.items.map(ofLibrary)) ?? []),
    [elsewhere, fiches.data, library.data],
  );
  const query = elsewhere ? fiches : library;
  const first = library.data?.pages[0];
  const total = elsewhere ? (fiches.data && !fiches.hasNextPage ? items.length : null) : (first?.total ?? null);
  return {
    items,
    total,
    /** `radarr`, `sonarr`: the service gave nothing, so an empty list says nothing. */
    unread: elsewhere ? [] : (first?.unread ?? []),
    isPending: query.isPending,
    isError: query.isError,
    error: query.error,
    hasNextPage: query.hasNextPage,
    isFetchingNextPage: query.isFetchingNextPage,
    fetchNextPage: () => void query.fetchNextPage(),
    refetch: (): Promise<unknown> => query.refetch(),
  };
}

export type Shelf = ReturnType<typeof useShelf>;
