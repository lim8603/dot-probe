/**
 * Vitest setup: every language is there at once, so a test may word a text in any of them, and the
 * console opens in Korean, which the tests read, whatever the language of the machine.
 */
import i18n from '../i18n';

Object.defineProperty(navigator, 'languages', { value: ['ko-KR'], configurable: true });

await i18n.loadLanguages(['en', 'zh']);
