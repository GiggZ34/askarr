/** Someone of the household a message can mention. */
export type Named = { id: string; name: string };

/** The same letters whatever the case and the accents: "Élodie" answers to "elo". */
function plain(text: string): string {
  return text
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase();
}

/**
 * What is being typed after an `@` at the end of the text: `""` right after the sign,
 * `"ca"` for "avec @ca". Null when the text does not end with a mention being typed.
 */
export function mentionQuery(text: string): string | null {
  const found = /(?:^|\s)@([^\s@]*)$/.exec(text);
  return found ? found[1] : null;
}

/** The people whose name starts with what is being typed. */
export function matching<T extends Named>(people: T[], query: string): T[] {
  const start = plain(query);
  return people.filter((person) => person.name !== '' && plain(person.name).startsWith(start));
}

/** The text with the mention being typed replaced by the whole name, ready for the next word. */
export function withMention(text: string, name: string): string {
  return `${text.replace(/@[^\s@]*$/, '')}@${name} `;
}

/** Where each `@Name` of these people stands in the text, the longest name first. */
function spans(text: string, people: Named[]): { start: number; end: number; person: Named }[] {
  const lower = plain(text);
  const found: { start: number; end: number; person: Named }[] = [];
  const byLength = [...people].filter((person) => person.name !== '').sort((a, b) => b.name.length - a.name.length);
  for (const person of byLength) {
    const needle = `@${plain(person.name)}`;
    let from = 0;
    for (;;) {
      const start = lower.indexOf(needle, from);
      if (start === -1) break;
      const end = start + needle.length;
      from = end;
      const before = start === 0 ? ' ' : lower[start - 1];
      const after = end >= lower.length ? ' ' : lower[end];
      // "@Sam" is not in "@Samuel", nor in "mail@Sam".
      if (!/\s/.test(before) || /[\p{L}\p{N}_]/u.test(after)) continue;
      if (found.some((span) => start < span.end && end > span.start)) continue;
      found.push({ start, end, person });
    }
  }
  return found.sort((a, b) => a.start - b.start);
}

/** The ids of the people a message mentions, each once, in the order of the text. */
export function mentioned(text: string, people: Named[]): string[] {
  const ids: string[] = [];
  for (const span of spans(text.normalize('NFC'), people)) {
    if (!ids.includes(span.person.id)) ids.push(span.person.id);
  }
  return ids;
}

/** The text cut at its mentions, to show them apart. */
export function splitMentions(shown: string, people: Named[]): { text: string; mention: boolean }[] {
  // Composed letters, so that a place in the text is the same with and without accents.
  const text = shown.normalize('NFC');
  const parts: { text: string; mention: boolean }[] = [];
  let at = 0;
  for (const span of spans(text, people)) {
    if (span.start > at) parts.push({ text: text.slice(at, span.start), mention: false });
    parts.push({ text: text.slice(span.start, span.end), mention: true });
    at = span.end;
  }
  if (at < text.length) parts.push({ text: text.slice(at), mention: false });
  return parts;
}
