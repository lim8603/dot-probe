import i18n, { type BackendModule, type ResourceKey } from 'i18next';
import { initReactI18next } from 'react-i18next';

import koCommon from './locales/ko/common.json';
import koFleet from './locales/ko/fleet.json';
import koAuth from './locales/ko/auth.json';
import koSolution from './locales/ko/solution.json';
import koSimulation from './locales/ko/simulation.json';

/**
 * i18n setup: react-i18next with Korean, English and Chinese, Korean by default.
 *
 * Korean comes with the app, as the default and what a missing text falls back to. The other two are
 * fetched when chosen, as a person reads one language and the texts are large.
 *
 * Namespaces are split by view (`common` plus one per view); a new view adds its own
 * namespace here.
 */
export const SUPPORTED_LANGUAGES = ['ko', 'en', 'zh'] as const;
export type SupportedLanguage = (typeof SUPPORTED_LANGUAGES)[number];

/** Whether `raw` is one of the console's languages. */
export function isSupportedLanguage(raw: unknown): raw is SupportedLanguage {
  return (SUPPORTED_LANGUAGES as readonly unknown[]).includes(raw);
}

/** Labels shown in the language switcher. */
export const LANGUAGE_LABELS: Record<SupportedLanguage, string> = {
  ko: '한국어',
  en: 'English',
  zh: '中文',
};

export const defaultNS = 'common';

export const resources = {
  ko: { common: koCommon, fleet: koFleet, auth: koAuth, solution: koSolution, simulation: koSimulation },
} as const;

const FETCHED: Record<string, () => Promise<object>> = {
  en: () => import('./locales/en'),
  zh: () => import('./locales/zh'),
};

/**
 * Hands i18next a chosen language's texts. `changeLanguage` waits for them, so the screen turns over
 * whole; if they cannot be fetched it reads Korean until the page is opened again.
 */
const fetchedLanguages: BackendModule = {
  type: 'backend',
  init: () => undefined,
  read: (language, namespace, done) => {
    const fetched = FETCHED[language]?.() ?? Promise.reject(new Error(`no texts for ${language}`));
    fetched.then(
      (texts) => done(null, (texts as Record<string, ResourceKey>)[namespace]),
      (error: unknown) => {
        console.error(`the ${language} texts did not load`, error);
        done(error as Error, false);
      },
    );
  },
};

void i18n.use(fetchedLanguages).use(initReactI18next).init({
  resources,
  partialBundledLanguages: true,
  lng: 'ko',
  fallbackLng: 'ko',
  supportedLngs: SUPPORTED_LANGUAGES,
  ns: ['common', 'fleet', 'auth', 'solution', 'simulation'],
  defaultNS,
  interpolation: { escapeValue: false }, // React already escapes output.
});

/**
 * Keeps the page's `lang` on the console language, which `index.html` can only fix at one: a
 * screen reader reads the words in that language, and the Korean line-break rule of the theme
 * applies to Korean alone.
 */
function followLanguage(lng: string) {
  if (typeof document !== 'undefined') document.documentElement.lang = lng;
}
followLanguage(i18n.language);
i18n.on('languageChanged', followLanguage);

export default i18n;
