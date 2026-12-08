/**
 * The country chosen on the list of countries, handed back to the subscriptions in
 * memory: a link from outside the app cannot change the person's country.
 */
export type CountryPick = { mode: 'home' | 'browse'; code: string };

let pending: CountryPick | null = null;

export function handCountry(pick: CountryPick): void {
  pending = pick;
}

/** The country chosen since the last call, once. */
export function takeCountry(): CountryPick | null {
  const pick = pending;
  pending = null;
  return pick;
}
