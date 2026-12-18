import type { TFunction } from 'i18next';

/**
 * The name a profile is shown under. The owner's has none until they give one or link a
 * Jellyfin account: it then reads "Owner".
 */
export function profileName(t: TFunction, profile: { name: string }): string {
  return profile.name.trim() === '' ? t('profiles.owner') : profile.name;
}
