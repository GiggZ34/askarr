import type { Schemas } from '@/api/client';
import type { Service } from '@/api/hooks';

/** Whether a service has what it needs to be called. Says nothing about it answering. */
export function isConfigured(settings: Schemas['SettingsView'], service: Service): boolean {
  switch (service) {
    case 'tmdb':
      return settings.tmdb.apiKey.isSet;
    case 'radarr':
      return Boolean(settings.radarr.url) && settings.radarr.apiKey.isSet;
    case 'sonarr':
      return Boolean(settings.sonarr.url) && settings.sonarr.apiKey.isSet;
    case 'jellyfin':
      return settings.jellyfin.connected;
  }
}
