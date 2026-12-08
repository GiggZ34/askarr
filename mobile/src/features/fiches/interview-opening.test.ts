import { handOpening, takeOpening } from './interview-opening';

describe('the opening of a review interview', () => {
  it('is taken once, for its own title', () => {
    handOpening('movie', 603, 'Un classique.');
    expect(takeOpening('tv', 603)).toBe('');
    expect(takeOpening('movie', 603)).toBe('Un classique.');
    expect(takeOpening('movie', 603)).toBe('');
  });
});
