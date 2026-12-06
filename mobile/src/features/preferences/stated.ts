import type { Schemas } from '@/api/client';

/** What a person states of their own taste. */
export type Preferences = Schemas['Preferences'];
export type Genre = Schemas['Genre'];
export type Watched = Schemas['Watched'];
export type Audience = Schemas['Audience'];

/** The genres offered, in the order of the screen. */
export const GENRES: Genre[] = [
  'action',
  'animation',
  'adventure',
  'comedy',
  'crime',
  'documentary',
  'drama',
  'family',
  'fantasy',
  'history',
  'horror',
  'music',
  'mystery',
  'romance',
  'science_fiction',
  'thriller',
  'war',
  'western',
];

export const WATCHED: Watched[] = ['film', 'series', 'anime'];
export const AUDIENCES: Audience[] = ['all', 'from10', 'from12', 'from16', 'adults'];
/** The longest films offered, in minutes. */
export const FILM_MINUTES = [120, 90];
/** The years before which nothing is proposed. */
export const FROM_YEARS = [1980, 2000];
export const MAX_ABOUT_CHARS = 600;

/** Nothing stated: what a profile starts from. */
export const NOTHING: Preferences = {
  about: '',
  likedGenres: [],
  avoidedGenres: [],
  watches: [],
  audience: 'adults',
  maxFilmMinutes: null,
  filmsFromYear: null,
};

export type GenreState = 'off' | 'liked' | 'avoided';

export function genreState(stated: Preferences, genre: Genre): GenreState {
  if (stated.likedGenres?.includes(genre)) return 'liked';
  if (stated.avoidedGenres?.includes(genre)) return 'avoided';
  return 'off';
}

/** One press on a genre: not stated, then liked, then avoided, then not stated again. */
export function withGenrePressed(stated: Preferences, genre: Genre): Preferences {
  const state = genreState(stated, genre);
  const liked = (stated.likedGenres ?? []).filter((other) => other !== genre);
  const avoided = (stated.avoidedGenres ?? []).filter((other) => other !== genre);
  return {
    ...stated,
    likedGenres: state === 'off' ? [...liked, genre] : liked,
    avoidedGenres: state === 'liked' ? [...avoided, genre] : avoided,
  };
}

/** One press on a kind of title: watched, or not said. */
export function withWatchedPressed(stated: Preferences, kind: Watched): Preferences {
  const watches = stated.watches ?? [];
  return {
    ...stated,
    watches: watches.includes(kind) ? watches.filter((other) => other !== kind) : [...watches, kind],
  };
}

function sorted(list: readonly string[] | undefined): string {
  return [...(list ?? [])].sort().join(',');
}

/** Whether two statements say the same, whatever the order of their lists. */
export function sameStated(a: Preferences, b: Preferences): boolean {
  return (
    (a.about ?? '').trim() === (b.about ?? '').trim() &&
    sorted(a.likedGenres) === sorted(b.likedGenres) &&
    sorted(a.avoidedGenres) === sorted(b.avoidedGenres) &&
    sorted(a.watches) === sorted(b.watches) &&
    (a.audience ?? 'adults') === (b.audience ?? 'adults') &&
    (a.maxFilmMinutes ?? null) === (b.maxFilmMinutes ?? null) &&
    (a.filmsFromYear ?? null) === (b.filmsFromYear ?? null)
  );
}

/** Whether nothing was stated yet. */
export function nothingStated(stated: Preferences): boolean {
  return sameStated(stated, NOTHING);
}
