/**
 * Probe 디자인 시스템 토큰 — 정본은 `design/design-system/tokens.json`(시안 32장에서 뽑은 값 +
 * 대비 보정 여덟). 이 파일은 그 값을 코드로 옮긴 사본이고, `tokens.test.ts` 가 두 파일이 갈리면 실패한다.
 * 값을 바꿀 때는 정본을 먼저 고친다.
 */

export type ThemeId = 'light' | 'dark';
export type Themed<T = string> = Readonly<Record<ThemeId, T>>;

/** 색 — 이름은 정본의 토큰 이름 그대로(kebab-case). `info` 는 정본에서 `{primary}` 참조다. */
export const color = {
  primary: { light: '#1565C0', dark: '#42A5F5' },
  'primary-light': { light: '#42A5F5', dark: '#42A5F5' },
  'primary-dark': { light: '#0D47A1', dark: '#0D47A1' },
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
  'text-faint': { light: '#737373', dark: '#8A8A8A' },
  'text-on-primary': { light: '#FFFFFF', dark: '#121212' },
  'text-on-error': { light: '#FFFFFF', dark: '#121212' },
  'text-on-warning': { light: '#212121', dark: '#212121' },
  'text-on-success': { light: '#FFFFFF', dark: '#FFFFFF' },
  'warning-text': { light: '#A84E00', dark: '#FFB74D' },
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
} as const satisfies Record<string, Themed>;

export type ColorToken = keyof typeof color;

export const fontFamily = {
  sans: '"Pretendard Variable", Pretendard, Roboto, "Helvetica Neue", Arial, sans-serif',
  mono: 'ui-monospace, SFMono-Regular, Menlo, monospace',
} as const;

export interface TypeStyle {
  readonly fontSize: string;
  readonly fontWeight: number;
  readonly lineHeight?: number;
  readonly letterSpacing?: string;
}

/** 글자 스타일 15 — `page-title` 부터 `code` 까지 정본의 groups 를 평평하게 편 것. */
export const typeStyle = {
  'page-title': { fontSize: '16px', fontWeight: 600 },
  'panel-title': { fontSize: '15px', fontWeight: 600 },
  'kpi-value': { fontSize: '16.5px', fontWeight: 700, lineHeight: 1 },
  'body-strong': { fontSize: '13.5px', fontWeight: 600 },
  body: { fontSize: '13px', fontWeight: 400, lineHeight: 1.5 },
  button: { fontSize: '13px', fontWeight: 600 },
  label: { fontSize: '12.5px', fontWeight: 600 },
  caption: { fontSize: '12px', fontWeight: 400, lineHeight: 1.5 },
  help: { fontSize: '11.5px', fontWeight: 400, lineHeight: 1.5 },
  'table-head': { fontSize: '11.5px', fontWeight: 600, letterSpacing: '0.03em' },
  chip: { fontSize: '12px', fontWeight: 500 },
  tag: { fontSize: '11.5px', fontWeight: 500 },
  badge: { fontSize: '10.5px', fontWeight: 700 },
  micro: { fontSize: '10px', fontWeight: 700, letterSpacing: '0.02em' },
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

/** `'13.5px'` → `13.5`. 토큰은 정본과 같은 문자열로 두고 테마가 숫자로 쓴다. */
export function px(value: string): number {
  return Number.parseFloat(value);
}

/**
 * 글자 크기(px 숫자) — `sx` 의 `fontSize` 는 리터럴 대신 이 이름을 쓴다(TASK-189 A12).
 * 값은 `typeStyle` 에서 온다 — 크기를 바꾸려면 저쪽 한 곳을 고친다. 아이콘 크기는 여기 들지 않는다.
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
