/**
 * Names of countries and languages, in the two languages of the app.
 *
 * The server gives codes (`JP`, `ja`). The JavaScript engine of the app cannot name
 * them itself, so the ones films and series most often carry are listed here; another
 * code is shown as it is.
 */

type Names = Record<string, readonly [fr: string, en: string]>;

const COUNTRIES: Names = {
  AR: ['Argentine', 'Argentina'],
  AT: ['Autriche', 'Austria'],
  AU: ['Australie', 'Australia'],
  BE: ['Belgique', 'Belgium'],
  BR: ['Brésil', 'Brazil'],
  CA: ['Canada', 'Canada'],
  CH: ['Suisse', 'Switzerland'],
  CL: ['Chili', 'Chile'],
  CN: ['Chine', 'China'],
  CO: ['Colombie', 'Colombia'],
  CZ: ['Tchéquie', 'Czechia'],
  DE: ['Allemagne', 'Germany'],
  DK: ['Danemark', 'Denmark'],
  ES: ['Espagne', 'Spain'],
  FI: ['Finlande', 'Finland'],
  FR: ['France', 'France'],
  GB: ['Royaume-Uni', 'United Kingdom'],
  GR: ['Grèce', 'Greece'],
  HK: ['Hong Kong', 'Hong Kong'],
  HU: ['Hongrie', 'Hungary'],
  ID: ['Indonésie', 'Indonesia'],
  IE: ['Irlande', 'Ireland'],
  IL: ['Israël', 'Israel'],
  IN: ['Inde', 'India'],
  IR: ['Iran', 'Iran'],
  IS: ['Islande', 'Iceland'],
  IT: ['Italie', 'Italy'],
  JP: ['Japon', 'Japan'],
  KR: ['Corée du Sud', 'South Korea'],
  LU: ['Luxembourg', 'Luxembourg'],
  MX: ['Mexique', 'Mexico'],
  NL: ['Pays-Bas', 'Netherlands'],
  NO: ['Norvège', 'Norway'],
  NZ: ['Nouvelle-Zélande', 'New Zealand'],
  PL: ['Pologne', 'Poland'],
  PT: ['Portugal', 'Portugal'],
  RU: ['Russie', 'Russia'],
  SE: ['Suède', 'Sweden'],
  TH: ['Thaïlande', 'Thailand'],
  TR: ['Turquie', 'Turkey'],
  TW: ['Taïwan', 'Taiwan'],
  US: ['États-Unis', 'United States'],
  ZA: ['Afrique du Sud', 'South Africa'],
};

const LANGUAGES: Names = {
  ar: ['Arabe', 'Arabic'],
  // TMDB's own code for Cantonese.
  cn: ['Cantonais', 'Cantonese'],
  cs: ['Tchèque', 'Czech'],
  da: ['Danois', 'Danish'],
  de: ['Allemand', 'German'],
  el: ['Grec', 'Greek'],
  en: ['Anglais', 'English'],
  es: ['Espagnol', 'Spanish'],
  fa: ['Persan', 'Persian'],
  fi: ['Finnois', 'Finnish'],
  fr: ['Français', 'French'],
  he: ['Hébreu', 'Hebrew'],
  hi: ['Hindi', 'Hindi'],
  hu: ['Hongrois', 'Hungarian'],
  id: ['Indonésien', 'Indonesian'],
  it: ['Italien', 'Italian'],
  ja: ['Japonais', 'Japanese'],
  ko: ['Coréen', 'Korean'],
  nl: ['Néerlandais', 'Dutch'],
  no: ['Norvégien', 'Norwegian'],
  pl: ['Polonais', 'Polish'],
  pt: ['Portugais', 'Portuguese'],
  ru: ['Russe', 'Russian'],
  sv: ['Suédois', 'Swedish'],
  th: ['Thaï', 'Thai'],
  tr: ['Turc', 'Turkish'],
  zh: ['Chinois', 'Chinese'],
};

function named(names: Names, code: string, language: string): string {
  const entry = names[code];
  if (!entry) return code;
  return language === 'fr' ? entry[0] : entry[1];
}

/** `JP` as `Japon` or `Japan`. An unlisted code is returned as it is. */
export function countryName(code: string, language: string): string {
  return named(COUNTRIES, code.toUpperCase(), language);
}

/** `ja` as `Japonais` or `Japanese`. An unlisted code is returned as it is. */
export function languageName(code: string, language: string): string {
  return named(LANGUAGES, code.toLowerCase(), language);
}
