import { shelfName, shelvesFor, uniqueTitles } from './shelves';

describe('shelvesFor', () => {
  it('shows four shelves for both kinds, the first one longer', () => {
    const shelves = shelvesFor('all');
    expect(shelves.map((shelf) => shelf.name)).toEqual([
      'discover.trending',
      'discover.popularMovies',
      'discover.popularSeries',
      'discover.upcoming',
    ]);
    expect(shelves.map((shelf) => shelf.preview)).toEqual([4, 2, 2, 2]);
    expect(shelves[0]?.type).toBeUndefined();
  });

  it('only keeps the shelves of the kind chosen', () => {
    expect(shelvesFor('movie').map((shelf) => [shelf.shelf, shelf.type])).toEqual([
      ['trending', 'movie'],
      ['popular', 'movie'],
      ['upcoming', 'movie'],
    ]);
    // There is no shelf of series about to be released.
    expect(shelvesFor('tv').map((shelf) => [shelf.shelf, shelf.type])).toEqual([
      ['trending', 'tv'],
      ['popular', 'tv'],
    ]);
  });
});

describe('shelfName', () => {
  it('names the popular shelf after its kind', () => {
    expect(shelfName('popular', 'tv')).toBe('discover.popularSeries');
    expect(shelfName('popular', 'movie')).toBe('discover.popularMovies');
    expect(shelfName('trending', 'tv')).toBe('discover.trending');
  });
});

describe('uniqueTitles', () => {
  it('keeps each title once, in order', () => {
    const matrix = { mediaType: 'movie', tmdbId: 603 };
    const bebop = { mediaType: 'tv', tmdbId: 603 };
    expect(uniqueTitles([{ items: [matrix, bebop] }, { items: [matrix] }])).toEqual([matrix, bebop]);
    expect(uniqueTitles(undefined)).toEqual([]);
  });
});
