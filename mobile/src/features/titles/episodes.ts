import type { TFunction } from 'i18next';

import type { Schemas } from '@/api/client';
import { formatShortDay } from '@/lib/format';

export type Episode = Schemas['Episode'];

/** What the library holds of a season: all of it, part of it, or nothing. */
export function seasonHeld(season: { episodes: number; available: number }): 'complete' | 'partial' | 'none' {
  if (season.available <= 0) return 'none';
  return season.available >= season.episodes ? 'complete' : 'partial';
}

/** An episode by its name, or by its number when TMDB has no name for it. */
export function episodeName(t: TFunction, episode: Pick<Episode, 'number' | 'name'>): string {
  return episode.name ?? t('episodes.unnamed', { episode: episode.number });
}

/** When an episode aired and how long it lasts: `17 janv. 2025 · 49 min`. */
export function episodeMeta(t: TFunction, episode: Pick<Episode, 'airDate' | 'runtimeMinutes'>, language: string): string {
  return [
    episode.airDate ? formatShortDay(episode.airDate, language) : null,
    episode.runtimeMinutes ? t('episodes.minutes', { count: episode.runtimeMinutes }) : null,
  ]
    .filter((part) => part !== null)
    .join(' · ');
}

/** An episode that can be asked for: aired, with no file and nothing under way. */
export function canTake(episode: Pick<Episode, 'status'>): boolean {
  return episode.status === 'absent';
}
