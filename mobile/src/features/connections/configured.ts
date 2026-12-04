import type { Schemas } from '@/api/client';
import { SERVICES, type Service } from '@/api/hooks';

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

/**
 * The services the assistant still has to go through: those that are not set, and those
 * that are set but do not answer. A phone paired with a server already in working order
 * has nothing to go through.
 */
export function servicesToSetUp(
  settings: Schemas['SettingsView'],
  services: Schemas['ServicesStatus'],
): Service[] {
  return SERVICES.filter((service) => !(isConfigured(settings, service) && services[service].reachable === true));
}

/** Whether nothing was ever set on this server: the phone being paired is its first. */
export function isNewServer(settings: Schemas['SettingsView']): boolean {
  return SERVICES.every((service) => !isConfigured(settings, service));
}
