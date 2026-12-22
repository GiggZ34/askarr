import type { TFunction } from 'i18next';

import { canTake, episodeMeta, episodeName, seasonHeld } from './episodes';

const t = ((key: string, values?: Record<string, unknown>) =>
  values ? `${key}:${Object.values(values).join(',')}` : key) as unknown as TFunction;

describe('episodes', () => {
  it('says what the library holds of a season', () => {
    expect(seasonHeld({ episodes: 10, available: 0 })).toBe('none');
    expect(seasonHeld({ episodes: 10, available: 4 })).toBe('partial');
    expect(seasonHeld({ episodes: 10, available: 10 })).toBe('complete');
    // A special Sonarr holds and TMDB does not count.
    expect(seasonHeld({ episodes: 10, available: 11 })).toBe('complete');
  });

  it('names an episode by its number when it has no name', () => {
    expect(episodeName(t, { number: 3, name: 'Attila' })).toBe('Attila');
    expect(episodeName(t, { number: 3, name: null })).toBe('episodes.unnamed:3');
  });

  it('gives the day and the length that are known', () => {
    expect(episodeMeta(t, { airDate: '2025-02-21', runtimeMinutes: 47 }, 'en')).toBe('Feb 21, 2025 · episodes.minutes:47');
    expect(episodeMeta(t, { airDate: null, runtimeMinutes: 47 }, 'en')).toBe('episodes.minutes:47');
    expect(episodeMeta(t, { airDate: null, runtimeMinutes: null }, 'en')).toBe('');
  });

  it('only lets an aired episode with nothing under way be asked for', () => {
    expect(canTake({ status: 'absent' })).toBe(true);
    for (const status of ['available', 'downloading', 'requested', 'upcoming'] as const) {
      expect(canTake({ status })).toBe(false);
    }
  });
});
