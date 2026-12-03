import type { TFunction } from 'i18next';

import type { Schemas } from '@/api/client';
import type { ArrService } from '@/api/hooks';
import { runtimeParts } from '@/lib/format';

export type Title = Schemas['Title'];
export type MediaType = Schemas['MediaType'];

/** Where the server adds a title: films go to Radarr, series to Sonarr. */
export function serviceFor(mediaType: MediaType): ArrService {
  return mediaType === 'movie' ? 'radarr' : 'sonarr';
}

function counted(t: TFunction, key: 'seasons' | 'episodes', n: number): string {
  return t(`media.${key}${n > 1 ? 'Many' : 'One'}`, { n });
}

/** `Film · 2024 · 2 h 46` or `Series · 1998 · 1 season, 26 episodes`, with what is known. */
export function titleMeta(t: TFunction, title: Schemas['TitleInfo'], runtimeMinutes?: number | null): string {
  const parts = [t(`media.${title.mediaType}`)];
  if (title.year) parts.push(String(title.year));
  if (runtimeMinutes) {
    const runtime = runtimeParts(runtimeMinutes);
    parts.push(t(runtime.hours > 0 ? 'media.runtimeHours' : 'media.runtimeMinutes', runtime));
  }
  const counts = [
    title.seasons ? counted(t, 'seasons', title.seasons) : null,
    title.episodes ? counted(t, 'episodes', title.episodes) : null,
  ].filter((count) => count !== null);
  if (counts.length > 0) parts.push(counts.join(', '));
  return parts.join(' · ');
}
