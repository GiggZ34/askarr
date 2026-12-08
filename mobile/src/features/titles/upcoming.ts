import type { TFunction } from 'i18next';

import type { Schemas } from '@/api/client';

export type Upcoming = Schemas['Upcoming'];

/** `16 déc.`, with the year when it is not the current one: `16 déc. 2030`. */
export function shortDay(day: string, language: string, today: Date = new Date()): string {
  const [year, month, date] = day.split('-').map(Number);
  if (!year || !month || !date) return day;
  return new Date(year, month - 1, date).toLocaleDateString(language, {
    day: 'numeric',
    month: 'short',
    ...(year === today.getFullYear() ? {} : { year: 'numeric' }),
  });
}

/**
 * When and where a title still to come comes out: "Au cinéma le 16 déc.", "Sur Netflix le
 * 14 janv.", "Saison 3 sur Apple TV+ le 9 janv.", or "Sortie le 1 janv." when where is not known.
 */
export function upcomingText(t: TFunction, upcoming: Upcoming, language: string, today: Date = new Date()): string {
  const day = shortDay(upcoming.date, language, today);
  const where =
    upcoming.kind === 'cinema'
      ? t('upcoming.cinema', { day })
      : upcoming.platform
        ? t('upcoming.platform', { platform: upcoming.platform, day })
        : t('upcoming.release', { day });
  return upcoming.season == null ? where : t('upcoming.season', { season: upcoming.season, where: lowerFirst(where) });
}

function lowerFirst(text: string): string {
  return text.charAt(0).toLowerCase() + text.slice(1);
}

/** Still to come and in the library: pre-ordered. */
export function isPreordered(library: Schemas['LibraryState'] | null | undefined, upcoming: Upcoming | null | undefined): boolean {
  return library?.status === 'wanted' && upcoming != null;
}
