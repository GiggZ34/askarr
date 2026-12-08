/**
 * What the review field held when the interview was asked for. It is handed over in
 * memory, not in the address of the screen: a link from outside the app could otherwise
 * send any text to the model as if the person had written it.
 */
const openings = new Map<string, string>();

const keyOf = (mediaType: string, tmdbId: number) => `${mediaType}:${tmdbId}`;

export function handOpening(mediaType: string, tmdbId: number, text: string): void {
  if (text === '') openings.delete(keyOf(mediaType, tmdbId));
  else openings.set(keyOf(mediaType, tmdbId), text);
}

/** The text handed over for this title, once: a second call finds nothing. */
export function takeOpening(mediaType: string, tmdbId: number): string {
  const key = keyOf(mediaType, tmdbId);
  const text = openings.get(key) ?? '';
  openings.delete(key);
  return text;
}
