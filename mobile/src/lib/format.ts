/** A rating out of 10 with one decimal, written the way the language does: `8,1` or `8.1`. */
export function formatRating(rating: number, language: string): string {
  const text = rating.toFixed(1);
  return language === 'fr' ? text.replace('.', ',') : text;
}

/** A length in minutes as hours and minutes. Minutes take two digits after an hour count. */
export function runtimeParts(totalMinutes: number): { hours: number; minutes: string } {
  const hours = Math.floor(totalMinutes / 60);
  const minutes = String(totalMinutes % 60);
  return { hours, minutes: hours > 0 ? minutes.padStart(2, '0') : minutes };
}
