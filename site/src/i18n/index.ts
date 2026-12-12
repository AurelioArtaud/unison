import { fr } from './fr';
import { en } from './en';

export const locales = ['fr', 'en'] as const;
export type Locale = (typeof locales)[number];

const dicts = { fr, en };

export function t(locale: Locale) {
  return dicts[locale];
}

export function homePath(locale: Locale) {
  return locale === 'fr' ? '/' : '/en/';
}

/** Path of the home page in the other locale. */
export function altPath(locale: Locale) {
  return homePath(locale === 'fr' ? 'en' : 'fr');
}
