/** The same letters whatever the case and the accents: "Élodie" answers to "elo". */
export function unaccented(text: string): string {
  return text
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase();
}
