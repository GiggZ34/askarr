/** A number with a fixed count of decimals, with a comma in French. */
export function formatNumber(value: number, decimals: number, language: string): string {
  const text = value.toFixed(decimals);
  return language.startsWith('fr') ? text.replace('.', ',') : text;
}

/**
 * A size given in GB, in the unit that says something: megabytes under 1 GB, one decimal
 * of a gigabyte up to 100 GB, none above.
 */
export function sizeParts(gb: number, language: string): { value: string; unit: 'mb' | 'gb' } {
  if (gb < 1) return { value: String(Math.round(gb * 1024)), unit: 'mb' };
  return { value: formatNumber(gb, gb >= 100 ? 0 : 1, language), unit: 'gb' };
}
