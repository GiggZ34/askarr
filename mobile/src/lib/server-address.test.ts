import {
  formatPairingCode,
  isCompletePairingCode,
  normalizeServerAddress,
  pairingLink,
  readPairingLink,
} from './server-address';

describe('normalizeServerAddress', () => {
  it('adds the scheme and the default port to a bare host', () => {
    expect(normalizeServerAddress('media')).toBe('http://media:5056');
    expect(normalizeServerAddress(' 192.168.1.20 ')).toBe('http://192.168.1.20:5056');
  });

  it('keeps a port that was typed', () => {
    expect(normalizeServerAddress('media:8080')).toBe('http://media:8080');
  });

  it('takes an address with its scheme as given', () => {
    expect(normalizeServerAddress('https://askarr.example.org/')).toBe('https://askarr.example.org');
    expect(normalizeServerAddress('http://media:5056/askarr/')).toBe('http://media:5056/askarr');
  });

  it('refuses what is not a plain http address', () => {
    for (const refused of ['', '   ', 'ftp://media', 'http://user:pw@media', 'http://media/?a=1', 'http://']) {
      expect(normalizeServerAddress(refused)).toBeNull();
    }
  });
});

describe('pairing codes', () => {
  it('formats what is typed', () => {
    expect(formatPairingCode('k7m2')).toBe('K7M2');
    expect(formatPairingCode('k7m29qxd')).toBe('K7M2-9QXD');
    expect(formatPairingCode(' k7m2-9qxd-extra ')).toBe('K7M2-9QXD');
  });

  it('knows when a code is complete', () => {
    expect(isCompletePairingCode('K7M2-9QX')).toBe(false);
    expect(isCompletePairingCode('k7m29qxd')).toBe(true);
  });
});

describe('pairing links', () => {
  it('round-trips an address and a code', () => {
    const link = pairingLink('http://media:5056', 'K7M2-9QXD');
    const params = Object.fromEntries(new URL(link).searchParams);
    expect(readPairingLink(params)).toEqual({ url: 'http://media:5056', code: 'K7M2-9QXD' });
  });

  it('drops what it cannot read', () => {
    expect(readPairingLink({ url: 'ftp://nope', code: '' })).toEqual({ url: undefined, code: undefined });
    expect(readPairingLink({ url: ['media', 'other'] })).toEqual({ url: 'http://media:5056', code: undefined });
  });
});
