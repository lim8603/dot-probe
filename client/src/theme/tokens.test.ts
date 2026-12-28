import { describe, expect, it } from 'vitest';
import canonicalJson from '../../../design/design-system/tokens.json' with { type: 'json' };
import { color, fontFamily, radius, shadow, size, spacing, typeStyle } from './tokens';

/** `tokens.ts` copies `design/design-system/tokens.json`; any drift in the canonical file shows up here. */
interface DesignSystem {
  color: { tokens: { name: string; value: Record<'light' | 'dark', string> }[] };
  type: {
    families: Record<'sans' | 'mono', string>;
    groups: {
      styles: {
        name: string;
        fontSize: string;
        fontWeight: number;
        lineHeight?: number;
        letterSpacing?: string;
      }[];
    }[];
  };
  spacing: { tokens: { name: string; value: string }[] };
  radius: { tokens: { name: string; value: string }[] };
  shadow: { tokens: { name: string; value: Record<'light' | 'dark', string> }[] };
  size: { tokens: { name: string; value: string }[] };
}

const canonical = canonicalJson as unknown as DesignSystem;

function flat<T>(tokens: { name: string; value: T }[]): Record<string, T> {
  return Object.fromEntries(tokens.map((t) => [t.name, t.value]));
}

describe('design tokens mirror design/design-system/tokens.json', () => {
  it('colors — every token, both themes; `{primary}` references resolve', () => {
    const named = flat(canonical.color.tokens);
    const resolve = (v: string) => (v === '{primary}' ? named.primary : { light: v, dark: v });
    const expected = Object.fromEntries(
      Object.entries(named).map(([name, value]) => [
        name,
        { light: resolve(value.light).light, dark: resolve(value.dark).dark },
      ]),
    );
    expect(color).toEqual(expected);
  });

  it('type — families and the fifteen styles', () => {
    expect(fontFamily).toEqual(canonical.type.families);
    const styles = Object.fromEntries(
      canonical.type.groups
        .flatMap((g) => g.styles)
        .map(({ name, fontSize, fontWeight, lineHeight, letterSpacing }) => [
          name,
          {
            fontSize,
            fontWeight,
            ...(lineHeight === undefined ? {} : { lineHeight }),
            ...(letterSpacing === undefined ? {} : { letterSpacing }),
          },
        ]),
    );
    expect(typeStyle).toEqual(styles);
  });

  it('spacing · radius · size · shadow', () => {
    expect(spacing).toEqual(flat(canonical.spacing.tokens));
    expect(radius).toEqual(flat(canonical.radius.tokens));
    expect(size).toEqual(flat(canonical.size.tokens));
    const shadows = flat(canonical.shadow.tokens);
    for (const [name, value] of Object.entries(shadows)) {
      expect(value.light, `${name} is theme-independent`).toBe(value.dark);
    }
    expect(shadow).toEqual(Object.fromEntries(Object.entries(shadows).map(([n, v]) => [n, v.light])));
  });
});
