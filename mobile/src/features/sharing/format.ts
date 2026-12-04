/** A number with a fixed count of decimals, with a comma in French. */
export function formatNumber(value: number, decimals: number, language: string): string {
  const text = value.toFixed(decimals);
  return language.startsWith('fr') ? text.replace('.', ',') : text;
}

/** A size in GB: one decimal, none from 100 GB up, where it would say nothing. */
export function formatGb(gb: number, language: string): string {
  return formatNumber(gb, gb >= 100 ? 0 : 1, language);
}
