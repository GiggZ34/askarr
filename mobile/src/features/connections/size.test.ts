import { formatSize, parseSize } from './size';

describe('parseSize', () => {
  it('reads a size with a comma or a point', () => {
    expect(parseSize('4')).toBe(4);
    expect(parseSize(' 1,5 ')).toBe(1.5);
    expect(parseSize('2.25')).toBe(2.25);
  });

  it('takes an empty field as no limit', () => {
    expect(parseSize('')).toBeNull();
    expect(parseSize('  ')).toBeNull();
  });

  it('refuses what is not a size', () => {
    expect(parseSize('4 Go')).toBeUndefined();
    expect(parseSize('-2')).toBeUndefined();
    expect(parseSize('1,5,2')).toBeUndefined();
  });
});

describe('formatSize', () => {
  it('shows nothing without a limit', () => {
    expect(formatSize(null, 'fr')).toBe('');
    expect(formatSize(undefined, 'en')).toBe('');
  });

  it('uses the decimal mark of the language', () => {
    expect(formatSize(1.5, 'fr')).toBe('1,5');
    expect(formatSize(1.5, 'en')).toBe('1.5');
    expect(formatSize(4, 'fr')).toBe('4');
  });
});
