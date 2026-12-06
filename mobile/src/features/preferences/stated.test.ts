import { NOTHING, genreState, nothingStated, sameStated, withGenrePressed, withWatchedPressed } from './stated';

describe('withGenrePressed', () => {
  it('goes from not stated to liked, to avoided, and back', () => {
    const liked = withGenrePressed(NOTHING, 'horror');
    expect(genreState(liked, 'horror')).toBe('liked');
    const avoided = withGenrePressed(liked, 'horror');
    expect(genreState(avoided, 'horror')).toBe('avoided');
    expect(avoided.likedGenres).toEqual([]);
    const off = withGenrePressed(avoided, 'horror');
    expect(genreState(off, 'horror')).toBe('off');
    expect(off).toEqual(NOTHING);
  });

  it('leaves the other genres as they were', () => {
    const stated = withGenrePressed(withGenrePressed(NOTHING, 'comedy'), 'horror');
    expect(withGenrePressed(stated, 'horror').likedGenres).toEqual(['comedy']);
  });
});

describe('withWatchedPressed', () => {
  it('adds a kind, then takes it away', () => {
    const films = withWatchedPressed(NOTHING, 'film');
    expect(films.watches).toEqual(['film']);
    expect(withWatchedPressed(films, 'film').watches).toEqual([]);
  });
});

describe('sameStated', () => {
  it('does not mind the order of the lists nor the spaces around the words', () => {
    const a = { ...NOTHING, about: ' SF posée ', likedGenres: ['comedy' as const, 'drama' as const] };
    const b = { ...NOTHING, about: 'SF posée', likedGenres: ['drama' as const, 'comedy' as const] };
    expect(sameStated(a, b)).toBe(true);
  });

  it('sees every field', () => {
    expect(sameStated(NOTHING, { ...NOTHING, audience: 'from12' })).toBe(false);
    expect(sameStated(NOTHING, { ...NOTHING, maxFilmMinutes: 120 })).toBe(false);
    expect(sameStated(NOTHING, { ...NOTHING, filmsFromYear: 1980 })).toBe(false);
    expect(sameStated(NOTHING, { ...NOTHING, watches: ['anime'] })).toBe(false);
    expect(sameStated(NOTHING, { ...NOTHING, avoidedGenres: ['horror'] })).toBe(false);
  });
});

describe('nothingStated', () => {
  it('is true for the defaults only', () => {
    expect(nothingStated(NOTHING)).toBe(true);
    expect(nothingStated({ ...NOTHING, about: '   ' })).toBe(true);
    expect(nothingStated({ ...NOTHING, likedGenres: ['comedy'] })).toBe(false);
  });
});
