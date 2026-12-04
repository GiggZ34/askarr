import { formatNumber, sizeParts } from './format';

describe('formatNumber', () => {
  it('writes a comma in French and a point in English', () => {
    expect(formatNumber(0.03, 2, 'fr')).toBe('0,03');
    expect(formatNumber(0.03, 2, 'en')).toBe('0.03');
    expect(formatNumber(2, 2, 'fr')).toBe('2,00');
  });
});

describe('sizeParts', () => {
  it('counts in megabytes under 1 GB', () => {
    expect(sizeParts(0.026, 'fr')).toEqual({ value: '27', unit: 'mb' });
    expect(sizeParts(0, 'fr')).toEqual({ value: '0', unit: 'mb' });
    expect(sizeParts(0.999, 'en')).toEqual({ value: '1023', unit: 'mb' });
  });

  it('keeps one decimal of a gigabyte up to 100 GB', () => {
    expect(sizeParts(1, 'fr')).toEqual({ value: '1,0', unit: 'gb' });
    expect(sizeParts(2.66, 'fr')).toEqual({ value: '2,7', unit: 'gb' });
    expect(sizeParts(41.5, 'en')).toEqual({ value: '41.5', unit: 'gb' });
  });

  it('drops the decimal from 100 GB up', () => {
    expect(sizeParts(1234.56, 'fr')).toEqual({ value: '1235', unit: 'gb' });
  });
});
