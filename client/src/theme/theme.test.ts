import { getContrastRatio } from '@mui/material/styles';
import { describe, expect, it } from 'vitest';
import { createAppTheme } from './theme';

/** A filled button wears `main` at rest and `dark` under the pointer, with the same word colour on both. */
describe('the words on a filled button stay readable', () => {
  for (const mode of ['light', 'dark'] as const) {
    for (const name of ['primary', 'error', 'success'] as const) {
      it(`${name} · ${mode}`, () => {
        const { main, dark, contrastText } = createAppTheme(mode).palette[name];
        expect(getContrastRatio(main, contrastText), 'at rest').toBeGreaterThanOrEqual(4.5);
        expect(getContrastRatio(dark, contrastText), 'under the pointer').toBeGreaterThanOrEqual(4.5);
      });
    }
  }
});
