/**
 * The text of a field while it is dictated: what it held before, then what was heard.
 * Nothing heard leaves the field as it was.
 */
export function withHeard(before: string, heard: string, maxLength: number): string {
  const said = heard.trim();
  if (said === '') return before;
  const start = before.trimEnd();
  return (start === '' ? said : `${start} ${said}`).slice(0, maxLength);
}

/** Time spent listening, as `0:07`. */
export function clock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}

/** The language the phone listens for: the one of the app. */
export function recognitionLanguage(appLanguage: string): string {
  return appLanguage.toLowerCase().startsWith('fr') ? 'fr-FR' : 'en-US';
}
