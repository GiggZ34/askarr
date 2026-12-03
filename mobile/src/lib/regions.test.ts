import { countryName, languageName } from './regions';

describe('countryName', () => {
  it('names a country in the language of the app', () => {
    expect(countryName('JP', 'fr')).toBe('Japon');
    expect(countryName('JP', 'en')).toBe('Japan');
    expect(countryName('us', 'fr')).toBe('États-Unis');
  });

  it('shows an unlisted code as it is', () => {
    expect(countryName('XX', 'fr')).toBe('XX');
  });
});

describe('languageName', () => {
  it('names a language in the language of the app', () => {
    expect(languageName('ja', 'fr')).toBe('Japonais');
    expect(languageName('EN', 'en')).toBe('English');
  });

  it('shows an unlisted code as it is', () => {
    expect(languageName('xx', 'en')).toBe('xx');
  });
});
