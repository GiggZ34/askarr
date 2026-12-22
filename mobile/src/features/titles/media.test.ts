import type { TFunction } from 'i18next';

import type { Schemas } from '@/api/client';

import { titleChips, watchedText } from './media';

const t = ((key: string, options?: object) => (options ? `${key} ${JSON.stringify(options)}` : key)) as unknown as TFunction;

const title = (changes: Partial<Schemas['TitleDetail']> = {}): Schemas['TitleDetail'] => ({
  mediaType: 'movie',
  tmdbId: 1,
  title: 'Perfect Blue',
  isAnime: false,
  genres: [],
  library: { status: 'absent' } as Schemas['LibraryState'],
  backdropUrl: null,
  cast: [],
  countries: [],
  directors: [],
  images: [],
  indexers: [],
  seasonList: [],
  ...changes,
});

describe('titleChips', () => {
  it('starts with the kind of title', () => {
    expect(titleChips(t, title())).toEqual([{ label: 'media.movie' }]);
  });

  it('adds the anime, the year, the length and the genres, in this order', () => {
    expect(
      titleChips(t, title({ isAnime: true, year: 1997, runtimeMinutes: 81, genres: ['Animation', 'Thriller'] })),
    ).toEqual([
      { label: 'media.movie' },
      { label: 'media.anime', accent: true },
      { label: '1997' },
      { label: 'media.runtimeHours {"hours":1,"minutes":"21"}' },
      { label: 'Animation' },
      { label: 'Thriller' },
    ]);
  });

  it('writes a length under one hour in minutes', () => {
    expect(titleChips(t, title({ runtimeMinutes: 45 }))[1]).toEqual({ label: 'media.runtimeMinutes {"hours":0,"minutes":"45"}' });
  });

  it('counts the seasons and episodes of a series, one or many', () => {
    expect(titleChips(t, title({ mediaType: 'tv', seasons: 1, episodes: 26 }))).toEqual([
      { label: 'media.tv' },
      { label: 'media.seasons {"count":1}' },
      { label: 'media.episodes {"count":26}' },
    ]);
    expect(titleChips(t, title({ mediaType: 'tv', seasons: 3, episodes: 1 })).slice(1)).toEqual([
      { label: 'media.seasons {"count":3}' },
      { label: 'media.episodes {"count":1}' },
    ]);
  });
});

describe('watchedText', () => {
  const fiche = (watchedAt: string | null): Schemas['FicheSummary'] => ({
    id: 'f1',
    hasReview: false,
    watchStatus: 'watched',
    watchedAt,
  });

  it('is nothing without a review', () => {
    expect(watchedText(t, null, 'en')).toBeNull();
    expect(watchedText(t, undefined, 'en')).toBeNull();
  });

  it('says watched when the day is not known', () => {
    expect(watchedText(t, fiche(null), 'en')).toBe('fiche.watched');
  });

  it('gives the day, in the language asked', () => {
    expect(watchedText(t, fiche('2024-03-12T12:00:00Z'), 'fr')).toBe('fiche.watchedOn {"date":"12 mars"}');
  });
});
