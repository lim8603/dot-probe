import i18n, { type BackendModule, type ResourceKey } from 'i18next';
import { initReactI18next } from 'react-i18next';

import { importLater } from './app/laterFiles';
import { askUntilHere } from './lib/askAgain';
import koCommon from './locales/ko/common.json';
import koFleet from './locales/ko/fleet.json';
import koAuth from './locales/ko/auth.json';
import koSolution from './locales/ko/solution.json';
import koSimulation from './locales/ko/simulation.json';

/**
 * i18n setup: react-i18next with Korean, English and Chinese.
 *
 * Korean comes with the app, as what a missing text falls back to. The other two are fetched when
 * needed, as a person reads one language and the texts are large. Which one the console opens in is
 * settled by the store, which knows whose session was saved, before the first render.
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

/** Where the language picked before signing in is kept, for this browser. */
export const LANGUAGE_STORAGE_KEY = 'probe.language';

/**
 * The first of a browser's `preferred` languages the console has, whatever region each names;
 * English when it has none of them.
 */
export function languageFor(preferred: readonly string[]): SupportedLanguage {
  return preferred.map((tag) => tag.toLowerCase().split('-')[0]).find(isSupportedLanguage) ?? 'en';
}

/** The language of a console nobody is signed in to: the one picked in this browser, else the browser's own. */
export function signedOutLanguage(): SupportedLanguage {
  const picked = typeof localStorage !== 'undefined' ? localStorage.getItem(LANGUAGE_STORAGE_KEY) : null;
  return isSupportedLanguage(picked) ? picked : languageFor(navigator.languages);
}

export const defaultNS = 'common';

export const resources = {
  ko: { common: koCommon, fleet: koFleet, auth: koAuth, solution: koSolution, simulation: koSimulation },
} as const;

const FETCHED: Record<string, () => Promise<object>> = {
  en: () => importLater('locales/en', () => import('./locales/en')),
  zh: () => importLater('locales/zh', () => import('./locales/zh')),
};

/**
 * Hands i18next a chosen language's texts. `changeLanguage` waits for them, so the screen turns over
 * whole. While they do not come it reads Korean, and turns over when they do; texts an update of the server
 * took away come only with a new page.
 */
const fetchedLanguages: BackendModule = {
  type: 'backend',
  init: () => undefined,
  read: (language, namespace, done) => {
    const load = FETCHED[language];
    const say = (error: unknown) => console.error(`the ${language} texts did not load`, error);
    const fetched = load ? askUntilHere(load, say) : Promise.reject(new Error(`no texts for ${language}`));
    fetched.then(
      (texts) => done(null, (texts as Record<string, ResourceKey>)[namespace]),
      (error: unknown) => done(error as Error, false),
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
 * applies to Korean alone. A language whose texts did not load is not the one on screen.
 */
function followLanguage(lng: string) {
  if (typeof document !== 'undefined') document.documentElement.lang = i18n.resolvedLanguage ?? lng;
}
followLanguage(i18n.language);
i18n.on('languageChanged', followLanguage);

/**
 * How long a screen stays empty for a language that is being fetched, ms: longer than a slow answer
 * takes, so that no other language shows first, and short enough that the page does not read as dead.
 */
export const LANGUAGE_WAIT_MS = 4_000;

/** The languages the wait ran out for and that have not come since. */
const overdue = new Set<SupportedLanguage>();

/**
 * Turns the console to `language`. Settles once it is on, or after {@link LANGUAGE_WAIT_MS} when its
 * texts do not answer: the caller then shows its screen in the language that is on, and `language`
 * turns on when it comes, unless another was picked meanwhile. One that is overdue is not waited for
 * again, so that a screen after the first does not start a wait of its own.
 */
export async function languageTurned(language: SupportedLanguage): Promise<void> {
  const on = i18n.changeLanguage(language).then(() => void overdue.delete(language));
  if (overdue.has(language)) return;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const wait = new Promise<void>((resolve) => {
    timer = setTimeout(() => {
      console.error(`the ${language} texts have not answered`);
      overdue.add(language);
      resolve();
    }, LANGUAGE_WAIT_MS);
  });
  await Promise.race([on, wait]);
  clearTimeout(timer);
}

export default i18n;
