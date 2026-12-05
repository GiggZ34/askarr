import { clock, recognitionLanguage, withHeard } from './transcript';

describe('withHeard', () => {
  it('adds what was heard after what the field held', () => {
    expect(withHeard('Slow and clever.', 'the ending is great', 100)).toBe('Slow and clever. the ending is great');
    expect(withHeard('Slow and clever.  ', ' the ending ', 100)).toBe('Slow and clever. the ending');
  });

  it('starts an empty field with what was heard', () => {
    expect(withHeard('', 'a classic', 100)).toBe('a classic');
    expect(withHeard('   ', 'a classic', 100)).toBe('a classic');
  });

  it('leaves the field as it was when nothing was heard', () => {
    expect(withHeard('Slow and clever. ', '  ', 100)).toBe('Slow and clever. ');
  });

  it('never goes past the length of the field', () => {
    expect(withHeard('abc', 'defgh', 6)).toBe('abc de');
  });
});

describe('clock', () => {
  it('shows minutes and seconds', () => {
    expect(clock(0)).toBe('0:00');
    expect(clock(7)).toBe('0:07');
    expect(clock(75)).toBe('1:15');
  });
});

describe('recognitionLanguage', () => {
  it('follows the language of the app', () => {
    expect(recognitionLanguage('fr')).toBe('fr-FR');
    expect(recognitionLanguage('fr-CA')).toBe('fr-FR');
    expect(recognitionLanguage('en')).toBe('en-US');
  });
});
