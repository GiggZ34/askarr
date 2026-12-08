import type { TFunction } from 'i18next';

import { fr } from '@/i18n/fr';

import { isPreordered, shortDay, upcomingText } from './upcoming';

// The French texts, filled the way i18next does.
const t = ((key: string, values: Record<string, unknown> = {}) => {
  const text = key.split('.').reduce<unknown>((node, part) => (node as Record<string, unknown>)[part], fr) as string;
  return text.replace(/{{(\w+)}}/g, (_, name: string) => String(values[name]));
}) as unknown as TFunction;

const today = new Date(2026, 11, 8);

describe('upcoming', () => {
  it('says the day, with the year when it is not this one', () => {
    expect(shortDay('2026-12-16', 'fr', today)).toBe('16 déc.');
    expect(shortDay('2030-12-16', 'fr', today)).toBe('16 déc. 2030');
  });

  it('says where it comes out', () => {
    expect(upcomingText(t, { date: '2026-12-16', kind: 'cinema' }, 'fr', today)).toBe('Au cinéma le 16 déc.');
    expect(upcomingText(t, { date: '2026-12-20', kind: 'platform', platform: 'Netflix' }, 'fr', today)).toBe(
      'Sur Netflix le 20 déc.',
    );
    expect(upcomingText(t, { date: '2026-12-20', kind: 'release' }, 'fr', today)).toBe('Sortie le 20 déc.');
    expect(
      upcomingText(t, { date: '2026-12-28', kind: 'platform', platform: 'Apple TV+', season: 3 }, 'fr', today),
    ).toBe('Saison 3 sur Apple TV+ le 28 déc.');
  });

  it('is pre-ordered once in the library, before it is out', () => {
    const soon = { date: '2026-12-16', kind: 'cinema' as const };
    expect(isPreordered({ status: 'wanted' }, soon)).toBe(true);
    expect(isPreordered({ status: 'absent' }, soon)).toBe(false);
    expect(isPreordered({ status: 'wanted' }, null)).toBe(false);
  });
});
