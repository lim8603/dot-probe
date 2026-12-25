/** Vitest setup: every language is there at once, so a test may word a text in any of them. */
import i18n from '../i18n';

await i18n.loadLanguages(['en', 'zh']);
