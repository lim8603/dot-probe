import { describe, expect, it } from 'vitest';

import i18n from '../../i18n';
import { SIGNAL_ROLES, STAGE_ACTIONS } from './useProtocols';

/**
 * The protocol editor's role and action combos show words, never the contract's codes, in every
 * language. The value lists are tied to the generated contract, so a value the server adds fails the
 * type check first and its missing word fails here.
 */
describe('protocol editor words', () => {
  for (const lng of ['ko', 'en', 'zh']) {
    // Keys are built from the value lists, so the typed key union cannot check them; this test does.
    const t = i18n.getFixedT(lng, 'solution') as unknown as (key: string) => string;

    it(`words every signal role and stage action in ${lng}`, () => {
      for (const role of SIGNAL_ROLES) {
        const key = `protocols.editor.roles.${role}`;
        expect(t(key), key).not.toBe(key);
      }
      for (const action of STAGE_ACTIONS) {
        const key = `protocols.editor.actions.${action}`;
        expect(t(key), key).not.toBe(key);
      }
    });
  }
});
