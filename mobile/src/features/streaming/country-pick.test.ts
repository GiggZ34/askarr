import { handCountry, takeCountry } from './country-pick';

describe('the country chosen', () => {
  it('comes back once', () => {
    expect(takeCountry()).toBeNull();
    handCountry({ mode: 'home', code: 'US' });
    expect(takeCountry()).toEqual({ mode: 'home', code: 'US' });
    expect(takeCountry()).toBeNull();
  });
});
