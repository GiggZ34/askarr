import { getLocales } from 'expo-localization';
import * as SecureStore from 'expo-secure-store';
import i18n, { type TFunction } from 'i18next';
import { initReactI18next } from 'react-i18next';

import { ApiError } from '@/api/client';

import { en } from './en';
import { fr } from './fr';

export type Language = 'fr' | 'en';

const LANGUAGE_KEY = 'askarr.language';

/** Language of the phone, limited to the two the app is written in. */
export function deviceLanguage(): Language {
  return getLocales()[0]?.languageCode === 'fr' ? 'fr' : 'en';
}

/** TMDB language and region that match the phone, such as `fr-FR` and `FR`. */
export function deviceCatalogLocale(): { language: string; region: string } {
  const locale = getLocales()[0];
  const language = locale?.languageCode ?? 'en';
  const region = locale?.regionCode ?? (language === 'fr' ? 'FR' : 'US');
  return { language: `${language}-${region}`, region };
}

void i18n.use(initReactI18next).init({
  resources: { fr: { translation: fr }, en: { translation: en } },
  lng: deviceLanguage(),
  fallbackLng: 'en',
  interpolation: { escapeValue: false },
});

/** Applies the language chosen in the app, if one was. Otherwise the phone's stays. */
export async function restoreLanguage(): Promise<void> {
  const stored = await SecureStore.getItemAsync(LANGUAGE_KEY);
  if (stored === 'fr' || stored === 'en') await i18n.changeLanguage(stored);
}

export async function setLanguage(language: Language): Promise<void> {
  await i18n.changeLanguage(language);
  await SecureStore.setItemAsync(LANGUAGE_KEY, language);
}

export function currentLanguage(): Language {
  return i18n.language === 'fr' ? 'fr' : 'en';
}

const SERVICE_ERROR = /^(tmdb|radarr|sonarr|jellyfin|prowlarr|qbittorrent|dispatcharr)_(unreachable|unauthorized|not_found|invalid_response|wrong_service)$/;

/** Text for a server error code. Unknown codes get a generic sentence that quotes them. */
export function errorCodeText(t: TFunction, code: string): string {
  const service = SERVICE_ERROR.exec(code);
  if (service) return t(`errors.service.${service[2]}`, { service: t(`services.${service[1]}`) });
  return t(`errors.${code}`, { defaultValue: t('errors.unknown', { code }) });
}

export function errorText(t: TFunction, error: unknown): string {
  return errorCodeText(t, error instanceof ApiError ? error.code : 'unknown_failure');
}

export default i18n;
