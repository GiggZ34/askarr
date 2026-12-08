import type { Schemas } from '@/api/client';
import { isConfigured } from '@/features/connections/configured';
import { platformLabel } from '@/features/streaming/choice';
import { type MediaType, serviceFor } from '@/features/titles/media';

export type WatchlistItem = Schemas['WatchlistItem'];

/** Whether the list holds this title. */
export function isKept(items: WatchlistItem[] | undefined, mediaType: MediaType, tmdbId: number): boolean {
  return (items ?? []).some((item) => item.mediaType === mediaType && item.tmdbId === tmdbId);
}

/**
 * Whether a title can be added to the server: Radarr for a film, Sonarr for a series.
 * Otherwise it is kept to watch. Unknown settings: adding, as before.
 */
export function canAdd(settings: Schemas['SettingsView'] | undefined, mediaType: MediaType): boolean {
  return settings === undefined || isConfigured(settings, serviceFor(mediaType));
}

/** A subscription a title is on, as a filter: "Netflix", or "Netflix US" abroad. */
export type PlatformFilter = { key: string; label: string };

const keyOf = (on: { providerId: number; country: string }) => `${on.country}:${on.providerId}`;

/** The subscriptions the titles of the list are on, the most frequent first. */
export function platformFilters(items: WatchlistItem[], home: string): PlatformFilter[] {
  const counted = new Map<string, PlatformFilter & { count: number }>();
  for (const item of items) {
    for (const on of item.onSubscriptions) {
      const key = keyOf(on);
      const known = counted.get(key);
      if (known) known.count += 1;
      else counted.set(key, { key, label: platformLabel(on, home), count: 1 });
    }
  }
  return [...counted.values()].sort((a, b) => b.count - a.count).map(({ key, label }) => ({ key, label }));
}

/** The titles on that subscription, or all of them without one. */
export function onPlatform(items: WatchlistItem[], key: string | null): WatchlistItem[] {
  if (key === null) return items;
  return items.filter((item) => item.onSubscriptions.some((on) => keyOf(on) === key));
}
