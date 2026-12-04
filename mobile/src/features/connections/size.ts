/**
 * Reads a size typed in GB, with a comma or a point. `null` is an empty field, which
 * means no limit; `undefined` is text that is not a size.
 */
export function parseSize(text: string): number | null | undefined {
  const trimmed = text.trim();
  if (trimmed === '') return null;
  const normalized = trimmed.replace(',', '.');
  return /^\d+(\.\d+)?$/.test(normalized) ? Number(normalized) : undefined;
}

/** A stored size as the field shows it: empty without a limit, with a comma in French. */
export function formatSize(gb: number | null | undefined, language: string): string {
  if (gb == null) return '';
  const text = String(gb);
  return language.startsWith('fr') ? text.replace('.', ',') : text;
}
