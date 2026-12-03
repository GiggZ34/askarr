import {
  formatPairingCode,
  isCompletePairingCode,
  isPrivateAddress,
  isUnencryptedPublicAddress,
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

describe('private and public addresses', () => {
  it('recognises the home network and Tailscale', () => {
    for (const address of [
      'http://192.168.1.20:5056',
      'http://10.0.0.5:5056',
      'http://172.20.1.1:5056',
      'http://100.77.216.72:5056',
      'http://media:5056',
      'http://media.local:5056',
      'http://media.tailnet.ts.net:5056',
      'http://localhost:5056',
      'http://[fd7a:115c:a1e0::1]:5056',
    ]) {
      expect(isPrivateAddress(address)).toBe(true);
      expect(isUnencryptedPublicAddress(address)).toBe(false);
    }
  });

  it('flags plain HTTP to anything else', () => {
    for (const address of ['http://askarr.example.org', 'http://8.8.8.8:5056', 'http://172.32.0.1', 'http://100.128.0.1']) {
      expect(isPrivateAddress(address)).toBe(false);
      expect(isUnencryptedPublicAddress(address)).toBe(true);
    }
  });

  it('accepts HTTPS to a public address', () => {
    expect(isUnencryptedPublicAddress('https://askarr.example.org')).toBe(false);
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
