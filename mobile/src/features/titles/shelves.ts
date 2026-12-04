import type { SearchScope, TitleShelf } from '@/api/hooks';

import type { MediaType } from './media';

/** A shelf of the Search tab: which list it shows, under which name, and how many tiles before "See all". */
export type ShelfSpec = {
  shelf: TitleShelf;
  type: MediaType | undefined;
  /** Translation key of its name. */
  name: string;
  preview: number;
};

/** Translation key of the name of a list. */
export function shelfName(shelf: TitleShelf, type: MediaType | undefined): string {
  if (shelf === 'trending') return 'discover.trending';
  if (shelf === 'upcoming') return 'discover.upcoming';
  return type === 'tv' ? 'discover.popularSeries' : 'discover.popularMovies';
}

function spec(shelf: TitleShelf, type: MediaType | undefined, preview: number): ShelfSpec {
  return { shelf, type, name: shelfName(shelf, type), preview };
}

/**
 * The shelves shown for a choice of kind. With both kinds, the first shelf is longer and
 * the others give a taste; with one kind, there are fewer shelves and each is longer.
 */
export function shelvesFor(scope: SearchScope): ShelfSpec[] {
  switch (scope) {
    case 'movie':
      return [spec('trending', 'movie', 4), spec('popular', 'movie', 4), spec('upcoming', 'movie', 4)];
    case 'tv':
      return [spec('trending', 'tv', 4), spec('popular', 'tv', 4)];
    default:
      return [
        spec('trending', undefined, 4),
        spec('popular', 'movie', 2),
        spec('popular', 'tv', 2),
        spec('upcoming', 'movie', 2),
      ];
  }
}

/** The titles of the pages read so far, each once: TMDB may repeat a title from a page to the next. */
export function uniqueTitles<T extends { mediaType: string; tmdbId: number }>(pages: { items: T[] }[] | undefined): T[] {
  const seen = new Set<string>();
  return (pages?.flatMap((page) => page.items) ?? []).filter((title) => {
    const key = `${title.mediaType}-${title.tmdbId}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}
