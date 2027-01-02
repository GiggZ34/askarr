import type { Schemas } from '@/api/client';

import { isNewServer, servicesToSetUp } from './configured';

type Settings = Schemas['SettingsView'];
type Services = Schemas['ServicesStatus'];

/** Settings where each service named is set, and the others are not. */
function settings(...set: string[]): Settings {
  const has = (service: string) => set.includes(service);
  return {
    tmdb: { apiKey: { isSet: has('tmdb') } },
    radarr: { url: has('radarr') ? 'http://media:7878' : null, apiKey: { isSet: has('radarr') } },
    sonarr: { url: has('sonarr') ? 'http://media:8989' : null, apiKey: { isSet: has('sonarr') } },
    jellyfin: { connected: has('jellyfin') },
  } as unknown as Settings;
}

/** A status where each service named answers, and the others do not. */
function status(...answering: string[]): Services {
  const one = (service: string) => ({ configured: true, reachable: answering.includes(service) });
  return {
    tmdb: one('tmdb'),
    radarr: one('radarr'),
    sonarr: one('sonarr'),
    jellyfin: one('jellyfin'),
    // Optional: the assistant never goes through it.
    prowlarr: { configured: false, reachable: null },
    qbittorrent: { configured: false, reachable: null },
    dispatcharr: { configured: false, reachable: null },
  };
}

const ALL = ['tmdb', 'radarr', 'sonarr', 'jellyfin'];

describe('servicesToSetUp', () => {
  it('has nothing to go through on a server in working order', () => {
    expect(servicesToSetUp(settings(...ALL), status(...ALL))).toEqual([]);
  });

  it('goes through every service on a new server, in order', () => {
    expect(servicesToSetUp(settings(), status())).toEqual(ALL);
  });

  it('only keeps what is missing', () => {
    expect(servicesToSetUp(settings('tmdb', 'radarr', 'sonarr'), status('tmdb', 'radarr', 'sonarr'))).toEqual([
      'jellyfin',
    ]);
  });

  it('keeps a service that is set but does not answer', () => {
    expect(servicesToSetUp(settings(...ALL), status('tmdb', 'sonarr', 'jellyfin'))).toEqual(['radarr']);
  });

  it('keeps a service the server has not checked', () => {
    const unchecked = { ...status(...ALL), sonarr: { configured: true, reachable: null } };
    expect(servicesToSetUp(settings(...ALL), unchecked)).toEqual(['sonarr']);
  });
});

describe('isNewServer', () => {
  it('is true only when nothing was ever set', () => {
    expect(isNewServer(settings())).toBe(true);
    expect(isNewServer(settings('tmdb'))).toBe(false);
  });
});
