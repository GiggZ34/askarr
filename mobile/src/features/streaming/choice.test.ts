import {
  type Offer,
  byName,
  type StreamingView,
  countryName,
  firstMine,
  isSubscribed,
  matching,
  platformLabel,
  toChoice,
  withToggled,
} from './choice';

const view: StreamingView = {
  country: 'FR',
  countryChosen: false,
  onlyMine: false,
  subscriptions: [{ providerId: 8, country: 'US', name: 'Netflix', logoUrl: null }],
};

const offer = (name: string, country: string, mine: boolean): Offer => ({
  providerId: 1,
  name,
  country,
  mine,
  kind: 'subscription',
  logoUrl: null,
});

describe('subscriptions', () => {
  it('lists by name from A to Z, a same name by country', () => {
    const named = (name: string, country = 'FR') => ({ name, country });
    expect(byName([named('Netflix', 'US'), named('apple TV+'), named('Écran'), named('Netflix'), named('Canal+')])).toEqual([
      named('apple TV+'),
      named('Canal+'),
      named('Écran'),
      named('Netflix'),
      named('Netflix', 'US'),
    ]);
  });

  it('sends back the country only when the person chose it', () => {
    expect(toChoice(view)).toEqual({ country: null, onlyMine: false, subscriptions: [{ providerId: 8, country: 'US' }] });
    expect(toChoice({ ...view, countryChosen: true }).country).toBe('FR');
  });

  it('adds a platform of a country, then takes it off', () => {
    const choice = toChoice(view);
    const added = withToggled(choice, 8, 'FR');
    expect(isSubscribed(added, 8, 'FR')).toBe(true);
    expect(isSubscribed(added, 8, 'US')).toBe(true);
    const removed = withToggled(added, 8, 'US');
    expect(removed.subscriptions).toEqual([{ providerId: 8, country: 'FR' }]);
  });
});

describe('search', () => {
  const platforms = [{ name: 'Disney Plus' }, { name: 'Canal+' }, { name: 'Télé Loisirs' }];

  it('ignores case, accents and word order', () => {
    expect(matching(platforms, 'plus disney')).toEqual([{ name: 'Disney Plus' }]);
    expect(matching(platforms, 'tele')).toEqual([{ name: 'Télé Loisirs' }]);
    expect(matching(platforms, '  ')).toEqual(platforms);
  });
});

describe('labels', () => {
  it('names a country by its code when it is not listed', () => {
    expect(countryName([{ code: 'US', name: 'États-Unis' }], 'US')).toBe('États-Unis');
    expect(countryName(undefined, 'BE')).toBe('BE');
  });

  it('adds the country of a subscription abroad', () => {
    expect(platformLabel(offer('Netflix', 'FR', true), 'FR')).toBe('Netflix');
    expect(platformLabel(offer('Netflix', 'US', true), 'FR')).toBe('Netflix US');
    expect(firstMine([offer('Canal+', 'FR', false), offer('Netflix', 'US', true)])?.name).toBe('Netflix');
    expect(firstMine([])).toBeUndefined();
  });
});
