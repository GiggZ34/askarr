import type { Schemas } from '@/api/client';

import { type WatchlistItem, canAdd, isKept, onPlatform, platformFilters } from './kept';

const item = (tmdbId: number, on: [number, string, string][]): WatchlistItem => ({
  mediaType: 'movie',
  tmdbId,
  title: `Film ${tmdbId}`,
  isAnime: false,
  genres: [],
  addedAt: '2026-12-08T10:00:00Z',
  onSubscriptions: on.map(([providerId, country, name]) => ({ providerId, country, name })),
});

const list = [
  item(1, [[8, 'FR', 'Netflix']]),
  item(2, [[8, 'US', 'Netflix'], [119, 'FR', 'Prime Video']]),
  item(3, [[8, 'FR', 'Netflix']]),
  item(4, []),
];

describe('the list', () => {
  it('knows the titles it holds', () => {
    expect(isKept(list, 'movie', 2)).toBe(true);
    expect(isKept(list, 'tv', 2)).toBe(false);
    expect(isKept(undefined, 'movie', 2)).toBe(false);
  });

  it('filters by subscription, the most frequent first, abroad named by country', () => {
    expect(platformFilters(list, 'FR')).toEqual([
      { key: 'FR:8', label: 'Netflix' },
      { key: 'US:8', label: 'Netflix US' },
      { key: 'FR:119', label: 'Prime Video' },
    ]);
    expect(onPlatform(list, 'FR:8').map((kept) => kept.tmdbId)).toEqual([1, 3]);
    expect(onPlatform(list, null)).toHaveLength(4);
  });
});

describe('adding', () => {
  const settings = (radarr: boolean) =>
    ({
      radarr: { url: radarr ? 'http://radarr' : '', apiKey: { isSet: radarr } },
      sonarr: { url: '', apiKey: { isSet: false } },
    }) as unknown as Schemas['SettingsView'];

  it('goes to Radarr or Sonarr only when it is set', () => {
    expect(canAdd(settings(true), 'movie')).toBe(true);
    expect(canAdd(settings(true), 'tv')).toBe(false);
    expect(canAdd(settings(false), 'movie')).toBe(false);
    expect(canAdd(undefined, 'tv')).toBe(true);
  });
});
