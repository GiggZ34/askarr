import { formatGb, formatNumber } from './format';

describe('formatNumber', () => {
  it('writes a comma in French and a point in English', () => {
    expect(formatNumber(0.03, 2, 'fr')).toBe('0,03');
    expect(formatNumber(0.03, 2, 'en')).toBe('0.03');
    expect(formatNumber(2, 2, 'fr')).toBe('2,00');
  });
});

describe('formatGb', () => {
  it('keeps one decimal under 100 GB', () => {
    expect(formatGb(2.84, 'fr')).toBe('2,8');
    expect(formatGb(41.5, 'en')).toBe('41.5');
    expect(formatGb(0, 'fr')).toBe('0,0');
  });

  it('drops the decimal from 100 GB up', () => {
    expect(formatGb(1234.56, 'fr')).toBe('1235');
  });
});
