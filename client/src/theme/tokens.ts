/**
 * Probe design system tokens. The source of truth is `design/design-system/tokens.json`; this file is
 * its copy in code, and `tokens.test.ts` fails when the two differ. Change the canonical file first.
 */

export type ThemeId = 'light' | 'dark';
export type Themed<T = string> = Readonly<Record<ThemeId, T>>;

/** Colours, named exactly as the canonical tokens (kebab-case). `info` is a `{primary}` reference there. */
export const color = {
  primary: { light: '#1565C0', dark: '#42A5F5' },
  'primary-light': { light: '#42A5F5', dark: '#42A5F5' },
  'primary-dark': { light: '#0D47A1', dark: '#1E88E5' },
  secondary: { light: '#00796B', dark: '#26A69A' },
  success: { light: '#2E7D32', dark: '#66BB6A' },
  warning: { light: '#F57C00', dark: '#FFB74D' },
  error: { light: '#D32F2F', dark: '#EF5350' },
  info: { light: '#1565C0', dark: '#42A5F5' },
  'bg-default': { light: '#F5F5F5', dark: '#121212' },
  'bg-paper': { light: '#FFFFFF', dark: '#1E1E1E' },
  'bg-nav': { light: '#FFFFFF', dark: '#1A1A1A' },
  'bg-subtle': { light: '#FAFAFA', dark: '#242424' },
  'bg-hover': { light: '#F7F9FC', dark: '#262626' },
  'bg-selected': { light: 'rgba(21, 101, 192, 0.08)', dark: 'rgba(66, 165, 245, 0.14)' },
  border: { light: '#E0E0E0', dark: '#333333' },
  'border-soft': { light: '#F0F0F0', dark: '#2A2A2A' },
  'text-primary': { light: '#212121', dark: '#F5F5F5' },
  'text-secondary': { light: '#666666', dark: '#9E9E9E' },
  'text-faint': { light: '#6B6B6B', dark: '#999999' },
  'text-on-primary': { light: '#FFFFFF', dark: '#121212' },
  'text-on-error': { light: '#FFFFFF', dark: '#121212' },
  'text-on-warning': { light: '#212121', dark: '#212121' },
  'text-on-success': { light: '#FFFFFF', dark: '#FFFFFF' },
  'warning-text': { light: '#A84E00', dark: '#FFB74D' },
  'success-text': { light: '#1B5E20', dark: '#66BB6A' },
  'error-text': { light: '#C62828', dark: '#FF7B72' },
  'chip-bg': { light: '#ECEFF1', dark: '#333333' },
  'chip-text': { light: '#455A64', dark: '#CFD8DC' },
  'fill-success': { light: '#2E7D32', dark: '#2E7D32' },
  'fill-warning': { light: '#F57C00', dark: '#F57C00' },
  'fill-neutral': { light: '#E0E0E0', dark: '#3A3A3A' },
  'text-on-neutral': { light: 'rgba(0, 0, 0, 0.8)', dark: '#DDDDDD' },
  'primary-outline': { light: 'rgba(21, 101, 192, 0.5)', dark: 'rgba(66, 165, 245, 0.5)' },
  'error-bg': { light: '#FDECEA', dark: '#2A1616' },
  'error-border': { light: '#F5C6C2', dark: '#5C2B2B' },
  'success-border': { light: '#C8E6C9', dark: '#3A5C3D' },
  scrim: { light: 'rgba(33, 33, 33, 0.45)', dark: 'rgba(0, 0, 0, 0.6)' },
  'action-disabled-bg': { light: 'rgba(0, 0, 0, 0.12)', dark: 'rgba(255, 255, 255, 0.12)' },
  'action-disabled': { light: 'rgba(0, 0, 0, 0.26)', dark: 'rgba(255, 255, 255, 0.3)' },
  'mode-manual': { light: '#8E24AA', dark: '#8E24AA' },
  'mode-maintenance': { light: '#546E7A', dark: '#546E7A' },
  'zone-wait': { light: '#8E24AA', dark: '#BA68C8' },
  'map-canvas': { light: '#EEF1F4', dark: '#181C1F' },
  'map-placeholder': { light: '#9AA5AF', dark: '#555555' },
  'map-payload': { light: '#455A64', dark: '#90A4AE' },
  'drawing-canvas': { light: '#FBFCFD', dark: '#171717' },
  'drawing-structure': { light: '#37474F', dark: '#E8E8E8' },
  'drawing-line': { light: '#546E7A', dark: '#7E9AAE' },
  'drawing-excluded': { light: '#90A4AE', dark: '#8D8D8D' },
  'drawing-ghost': { light: '#B0BEC5', dark: '#5C6B74' },
  'brand-deep': { light: '#123772', dark: '#123772' },
  'brand-night': { light: '#101827', dark: '#101827' },
} as const satisfies Record<string, Themed>;

export type ColorToken = keyof typeof color;

export const fontFamily = {
  sans: '"Pretendard Variable", Pretendard, Roboto, "Helvetica Neue", Arial, sans-serif',
  mono: "ui-monospace, SFMono-Regular, Menlo, Consolas, 'Cascadia Mono', monospace",
} as const;

export interface TypeStyle {
  readonly fontSize: string;
  readonly fontWeight: number;
  readonly lineHeight?: number;
  readonly letterSpacing?: string;
}

/**
 * The fifteen text styles, `page-title` through `code`, flattened from the canonical groups.
 *
 * Fifteen names share five sizes (18, 14, 13, 12 and 11 px). The names say where a size is used;
 * the sizes stay few enough that the eye tells them apart, so hierarchy comes from size and weight
 * rather than from borders and grey panels drawn around text.
 */
export const typeStyle = {
  'page-title': { fontSize: '18px', fontWeight: 600 },
  'panel-title': { fontSize: '14px', fontWeight: 600 },
  'kpi-value': { fontSize: '18px', fontWeight: 700, lineHeight: 1 },
  'body-strong': { fontSize: '13px', fontWeight: 600 },
  body: { fontSize: '13px', fontWeight: 400, lineHeight: 1.5 },
  button: { fontSize: '13px', fontWeight: 600 },
  label: { fontSize: '12px', fontWeight: 600 },
  caption: { fontSize: '12px', fontWeight: 400, lineHeight: 1.5 },
  help: { fontSize: '12px', fontWeight: 400, lineHeight: 1.5 },
  'table-head': { fontSize: '12px', fontWeight: 600, letterSpacing: '0.03em' },
  chip: { fontSize: '12px', fontWeight: 500 },
  tag: { fontSize: '11px', fontWeight: 500 },
  badge: { fontSize: '11px', fontWeight: 700 },
  micro: { fontSize: '11px', fontWeight: 700, letterSpacing: '0.02em' },
  code: { fontSize: '12px', fontWeight: 400 },
} as const satisfies Record<string, TypeStyle>;

export const spacing = {
  'space-0.5': '4px',
  'space-1.5': '6px',
  'space-2': '8px',
  'space-2.5': '10px',
  'space-3': '12px',
  'space-4': '16px',
  'space-5': '20px',
  'space-6': '24px',
  'space-8': '32px',
} as const;

export const radius = {
  'radius-xs': '3px',
  'radius-sm': '4px',
  'radius-md': '6px',
  'radius-lg': '8px',
  'radius-xl': '10px',
  'radius-pill': '11px',
} as const;

export const shadow = {
  'shadow-dialog': '0 12px 36px rgba(0, 0, 0, 0.3)',
  'shadow-popover': '0 10px 28px rgba(0, 0, 0, 0.22)',
  'shadow-drawer': '-12px 0 32px rgba(0, 0, 0, 0.18)',
} as const;

export const size = {
  'control-height-sm': '30px',
  'control-height': '34px',
  'menu-item-height': '32px',
  'chip-height': '22px',
  'tag-height': '20px',
  'row-select-bar': '3px',
  'list-panel-width': '452px',
} as const;

/** `'13.5px'` -> `13.5`. Tokens keep the canonical strings; the theme uses the numbers. */
export function px(value: string): number {
  return Number.parseFloat(value);
}

/**
 * Font sizes (px numbers). `sx` uses these names for `fontSize` instead of literals.
 * Values come from `typeStyle`, so a size changes in one place. Icon sizes are not here.
 */
export const fs = {
  micro: px(typeStyle.micro.fontSize),
  badge: px(typeStyle.badge.fontSize),
  help: px(typeStyle.help.fontSize),
  tag: px(typeStyle.tag.fontSize),
  tableHead: px(typeStyle['table-head'].fontSize),
  caption: px(typeStyle.caption.fontSize),
  chip: px(typeStyle.chip.fontSize),
  code: px(typeStyle.code.fontSize),
  label: px(typeStyle.label.fontSize),
  body: px(typeStyle.body.fontSize),
  bodyStrong: px(typeStyle['body-strong'].fontSize),
  panelTitle: px(typeStyle['panel-title'].fontSize),
  pageTitle: px(typeStyle['page-title'].fontSize),
  kpi: px(typeStyle['kpi-value'].fontSize),
} as const;
