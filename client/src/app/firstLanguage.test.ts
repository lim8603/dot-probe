import { afterEach, describe, expect, it, vi } from 'vitest';
import { LANGUAGE_STORAGE_KEY, languageFor } from '../i18n';
import { AUTH_STORAGE_KEY, languageChosen, loggedOut, login } from '../features/auth/authSlice';

afterEach(() => vi.unstubAllGlobals());

describe('languageFor', () => {
  it.each([
    [['ko-KR', 'en-US'], 'ko'],
    [['ko'], 'ko'],
    [['en-GB'], 'en'],
    [['zh-TW', 'en'], 'zh'],
    [['zh-Hans-CN'], 'zh'],
    [['ZH-cn'], 'zh'],
    [['fr-FR', 'fr'], 'en'],
    // The next one the person reads, when the console lacks the first.
    [['fr-FR', 'ko-KR', 'en'], 'ko'],
    [[], 'en'],
  ])('%j opens in %s', (preferred, language) => {
    expect(languageFor(preferred)).toBe(language);
  });
});

/** Opens the console anew in a browser that prefers `preferred` and has `stored`. */
async function opened(preferred: string[], stored: Record<string, string> = {}) {
  const kept = new Map(Object.entries(stored));
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => void kept.set(key, value),
    removeItem: (key: string) => void kept.delete(key),
  });
  vi.stubGlobal('navigator', { languages: preferred });
  vi.resetModules();
  const { store, firstLanguageShown } = await import('./store');
  const { default: i18n } = await import('../i18n');
  await firstLanguageShown;
  return { store, i18n, kept };
}

const session = (language?: string) => ({
  token: 'acc',
  refreshToken: 'ref',
  fleetToken: 'flt',
  user: { id: 'u1', name: 'u1', role: 'operator', ...(language ? { language } : {}) },
});
const signedInAs = (language?: string) => ({ type: login.fulfilled.type, payload: session(language) });
const saved = (language?: string) => ({ [AUTH_STORAGE_KEY]: JSON.stringify(session(language)) });

describe('the language the console opens in', () => {
  it('is the browser’s before signing in, and the one picked there once there is one', async () => {
    expect((await opened(['fr-FR'])).i18n.language).toBe('en');
    expect((await opened(['zh-CN'])).i18n.language).toBe('zh');
    expect((await opened(['zh-CN'], { [LANGUAGE_STORAGE_KEY]: 'ko' })).i18n.language).toBe('ko');
    // A value the console does not know is no pick.
    expect((await opened(['zh-CN'], { [LANGUAGE_STORAGE_KEY]: 'fr' })).i18n.language).toBe('zh');
  });

  it('is that of the account a saved session is of, and the browser’s for an account without one', async () => {
    expect((await opened(['en-US'], { ...saved('ko'), [LANGUAGE_STORAGE_KEY]: 'zh' })).i18n.language).toBe('ko');
    expect((await opened(['en-US'], saved())).i18n.language).toBe('en');
    expect((await opened(['en-US'], { ...saved(), [LANGUAGE_STORAGE_KEY]: 'zh' })).i18n.language).toBe('zh');
  });

  it('turns to the account’s on signing in, stays for an account without one, and turns back on leaving', async () => {
    const { store, i18n } = await opened(['en-US']);
    store.dispatch(signedInAs());
    expect(i18n.language).toBe('en');
    store.dispatch(loggedOut());
    store.dispatch(signedInAs('ko'));
    await vi.waitFor(() => expect(i18n.language).toBe('ko'));
    store.dispatch(loggedOut());
    await vi.waitFor(() => expect(i18n.language).toBe('en'));
  });

  it('is kept in the browser when picked before signing in, and on the account alone after', async () => {
    const { store, kept } = await opened(['en-US']);
    store.dispatch(languageChosen('zh'));
    expect(kept.get(LANGUAGE_STORAGE_KEY)).toBe('zh');
    store.dispatch(signedInAs('ko'));
    store.dispatch(languageChosen('en'));
    expect(kept.get(LANGUAGE_STORAGE_KEY)).toBe('zh');
    expect(JSON.parse(kept.get(AUTH_STORAGE_KEY)!)).toMatchObject({ user: { language: 'en' } });
  });
});
