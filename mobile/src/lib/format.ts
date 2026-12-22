/** A rating out of 10 with one decimal, written the way the language does: `8,1` or `8.1`. */
export function formatRating(rating: number, language: string): string {
  const text = rating.toFixed(1);
  return language === 'fr' ? text.replace('.', ',') : text;
}

/**
 * A day given as `1995-11-18`, written out: `18 novembre 1995`. The parts are read as
 * they are, so that the day does not shift with the time zone of the phone.
 */
export function formatDay(day: string, language: string): string {
  const [year, month, date] = day.split('-').map(Number);
  if (!year || !month || !date) return day;
  return new Date(year, month - 1, date).toLocaleDateString(language, { day: 'numeric', month: 'long', year: 'numeric' });
}

/** The same day in short: `18 nov. 1995`. */
export function formatShortDay(day: string, language: string): string {
  const [year, month, date] = day.split('-').map(Number);
  if (!year || !month || !date) return day;
  return new Date(year, month - 1, date).toLocaleDateString(language, { day: 'numeric', month: 'short', year: 'numeric' });
}

/** A length in minutes as hours and minutes. Minutes take two digits after an hour count. */
export function runtimeParts(totalMinutes: number): { hours: number; minutes: string } {
  const hours = Math.floor(totalMinutes / 60);
  const minutes = String(totalMinutes % 60);
  return { hours, minutes: hours > 0 ? minutes.padStart(2, '0') : minutes };
}
