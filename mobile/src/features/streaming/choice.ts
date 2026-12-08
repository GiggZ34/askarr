import type { Schemas } from '@/api/client';
import { unaccented } from '@/lib/text';

export type StreamingView = Schemas['StreamingView'];
export type StreamingChoice = Schemas['StreamingChoice'];
export type StreamingPlatform = Schemas['StreamingPlatform'];
export type Country = Schemas['Country'];
export type Offer = Schemas['Offer'];

/** What is sent back to save, from what the server shows. */
export function toChoice(view: StreamingView): StreamingChoice {
  return {
    country: view.countryChosen ? view.country : null,
    onlyMine: view.onlyMine,
    subscriptions: view.subscriptions.map(({ providerId, country }) => ({ providerId, country })),
  };
}

export function isSubscribed(choice: StreamingChoice, providerId: number, country: string): boolean {
  return (choice.subscriptions ?? []).some((sub) => sub.providerId === providerId && sub.country === country);
}

/** The same choice, with this platform of this country added, or taken off. */
export function withToggled(choice: StreamingChoice, providerId: number, country: string): StreamingChoice {
  const subscriptions = choice.subscriptions ?? [];
  return {
    ...choice,
    subscriptions: isSubscribed(choice, providerId, country)
      ? subscriptions.filter((sub) => !(sub.providerId === providerId && sub.country === country))
      : [...subscriptions, { providerId, country }],
  };
}

/** Lower case, without accents: "Télé" is found by "tele". */
export function folded(text: string): string {
  return unaccented(text).trim();
}

/** By name, from A to Z whatever the case and the accents; a same name by country. */
export function byName<T extends { name: string; country?: string }>(items: T[]): T[] {
  return [...items].sort(
    (a, b) =>
      a.name.localeCompare(b.name, 'fr', { sensitivity: 'base' }) || (a.country ?? '').localeCompare(b.country ?? ''),
  );
}

/** The items whose name holds the words searched, in any order. */
export function matching<T extends { name: string }>(items: T[], query: string): T[] {
  const words = folded(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return items;
  return items.filter((item) => {
    const name = folded(item.name);
    return words.every((word) => name.includes(word));
  });
}

export function countryName(countries: Country[] | undefined, code: string): string {
  return countries?.find((country) => country.code === code)?.name ?? code;
}

/** The first subscription of the person that includes the title. */
export function firstMine(offers: Offer[] | undefined): Offer | undefined {
  return offers?.find((offer) => offer.mine);
}

/** "Netflix", or "Netflix US" for a subscription of another country. */
export function platformLabel(offer: Pick<Offer, 'name' | 'country'>, home: string): string {
  return offer.country === home ? offer.name : `${offer.name} ${offer.country}`;
}
