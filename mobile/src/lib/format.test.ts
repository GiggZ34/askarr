import { formatDay, formatRating, runtimeParts } from './format';

describe('formatDay', () => {
  it('writes the day out in the language asked', () => {
    expect(formatDay('1995-11-18', 'fr')).toBe('18 novembre 1995');
    expect(formatDay('1995-11-18', 'en')).toContain('1995');
  });

  it('gives back what is not a day', () => {
    expect(formatDay('soon', 'fr')).toBe('soon');
  });
});

describe('formatRating', () => {
  it('keeps one decimal', () => {
    expect(formatRating(8, 'en')).toBe('8.0');
    expect(formatRating(7.849, 'en')).toBe('7.8');
  });

  it('uses a comma in French', () => {
    expect(formatRating(8.1, 'fr')).toBe('8,1');
  });
});

describe('runtimeParts', () => {
  it('splits hours and minutes', () => {
    expect(runtimeParts(166)).toEqual({ hours: 2, minutes: '46' });
  });

  it('pads the minutes after an hour count', () => {
    expect(runtimeParts(124)).toEqual({ hours: 2, minutes: '04' });
    expect(runtimeParts(120)).toEqual({ hours: 2, minutes: '00' });
  });

  it('leaves the minutes alone under one hour', () => {
    expect(runtimeParts(7)).toEqual({ hours: 0, minutes: '7' });
  });
});
