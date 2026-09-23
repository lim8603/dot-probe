import { alpha, createTheme, type Theme } from '@mui/material/styles';
import type { PaletteMode } from '@mui/material';
import { koKR, enUS, zhCN, type Localization } from '@mui/material/locale';
import {
  koKR as gridKoKR,
  enUS as gridEnUS,
  zhCN as gridZhCN,
} from '@mui/x-data-grid/locales';
// Registers MuiDataGrid in the MUI theme `components` type (module augmentation).
import type {} from '@mui/x-data-grid/themeAugmentation';
import type { SupportedLanguage } from '../i18n';
import { color, fontFamily, px, radius, shadow, size, spacing, typeStyle, type ThemeId } from './tokens';

/**
 * Probe MUI 테마 — `design/design-system/tokens.json`(→ `tokens.ts`)을 MUI 로 내린 밀도 · 척도 층.
 * 시안의 인상 = 본문 13px · 컨트롤 30~34px · 칩 22px · 표 머리 11.5px · 패널 = paper + 1px 테두리(그림자 없음).
 * 화면은 `size` · `fontSize` 를 손으로 붙이지 않는다 — 여기서 기본값으로 내려간다(TASK-189 S1).
 */

/**
 * 고정폭 = 기계가 읽는 값(신호 · 비트 · JSON · 해시 · 주소)에만. 토큰 스택은 Windows 에 맞는 이름이 없어 한국어
 * 로캘에서 굴림체로 떨어진다(Master #212) — Consolas · Cascadia Mono 를 앞에 둔다.
 */
export const MONO_FONT = fontFamily.mono.replace(/monospace$/, "Consolas, 'Cascadia Mono', monospace");

declare module '@mui/material/styles' {
  /** 디자인 시스템에만 있는 색 — MUI 팔레트 칸이 없는 토큰. */
  interface ProbePalette {
    textFaint: string;
    borderSoft: string;
    bgSubtle: string;
    bgNav: string;
    bgHover: string;
    bgSelected: string;
    chipBg: string;
    chipText: string;
    fillSuccess: string;
    fillWarning: string;
    fillNeutral: string;
    textOnNeutral: string;
    textOnSuccess: string;
    warningText: string;
    errorText: string;
    errorBg: string;
    errorBorder: string;
    successBorder: string;
    primaryOutline: string;
    scrim: string;
  }
  interface Palette {
    probe: ProbePalette;
  }
  interface PaletteOptions {
    probe?: ProbePalette;
  }
  interface TypographyVariants {
    help: React.CSSProperties;
    kpi: React.CSSProperties;
    tag: React.CSSProperties;
    badge: React.CSSProperties;
    micro: React.CSSProperties;
    code: React.CSSProperties;
  }
  interface TypographyVariantsOptions {
    help?: React.CSSProperties;
    kpi?: React.CSSProperties;
    tag?: React.CSSProperties;
    badge?: React.CSSProperties;
    micro?: React.CSSProperties;
    code?: React.CSSProperties;
  }
}

declare module '@mui/material/Typography' {
  interface TypographyPropsVariantOverrides {
    help: true;
    kpi: true;
    tag: true;
    badge: true;
    micro: true;
    code: true;
  }
}

/** 글자 단위 꾸밈(`withUnit` · `SchemaFields`) — `:has` 는 겹칠 수 없어 클래스로 가른다. */
const UNIT_ADORNMENT = '.probe-unit';
const REQUIRED_TAG: Record<SupportedLanguage, string> = { ko: '필수', en: 'Required', zh: '必填' };

const MUI_LOCALES: Record<SupportedLanguage, Localization> = { ko: koKR, en: enUS, zh: zhCN };
const GRID_LOCALES: Record<SupportedLanguage, typeof gridKoKR> = { ko: gridKoKR, en: gridEnUS, zh: gridZhCN };

const R = {
  xs: px(radius['radius-xs']),
  sm: px(radius['radius-sm']),
  md: px(radius['radius-md']),
  lg: px(radius['radius-lg']),
  xl: px(radius['radius-xl']),
  pill: px(radius['radius-pill']),
};
const SP = {
  '0.5': px(spacing['space-0.5']),
  '1.5': px(spacing['space-1.5']),
  '2': px(spacing['space-2']),
  '2.5': px(spacing['space-2.5']),
  '3': px(spacing['space-3']),
  '4': px(spacing['space-4']),
  '5': px(spacing['space-5']),
};
const SZ = {
  controlSm: px(size['control-height-sm']),
  control: px(size['control-height']),
  menuItem: px(size['menu-item-height']),
  chip: px(size['chip-height']),
  tag: px(size['tag-height']),
  selectBar: px(size['row-select-bar']),
};

/** 글자 스타일 토큰 → MUI typography variant 조각(px 숫자). */
function type(name: keyof typeof typeStyle) {
  const t = typeStyle[name];
  return {
    fontSize: px(t.fontSize),
    fontWeight: t.fontWeight,
    ...('lineHeight' in t ? { lineHeight: t.lineHeight } : {}),
    ...('letterSpacing' in t ? { letterSpacing: t.letterSpacing } : {}),
  };
}

function palette(mode: ThemeId) {
  const c = (name: keyof typeof color) => color[name][mode];
  return {
    mode,
    primary: {
      main: c('primary'),
      light: c('primary-light'),
      dark: c('primary-dark'),
      contrastText: c('text-on-primary'),
    },
    secondary: { main: c('secondary') },
    error: { main: c('error'), contrastText: c('text-on-error') },
    warning: { main: c('warning'), contrastText: c('text-on-warning') },
    // 다크의 성공 초록은 밝아(#66BB6A) 채움 위 글자가 짙다 — 칩 채움(fill-success)은 두 테마 모두 진한 초록 + 흰 글자.
    success: { main: c('success'), contrastText: mode === 'dark' ? '#121212' : c('text-on-success') },
    info: { main: c('info'), contrastText: c('text-on-primary') },
    background: { default: c('bg-default'), paper: c('bg-paper') },
    text: { primary: c('text-primary'), secondary: c('text-secondary'), disabled: c('action-disabled') },
    divider: c('border'),
    action: {
      hover: c('bg-hover'),
      selected: c('bg-selected'),
      disabled: c('action-disabled'),
      disabledBackground: c('action-disabled-bg'),
    },
    probe: {
      textFaint: c('text-faint'),
      borderSoft: c('border-soft'),
      bgSubtle: c('bg-subtle'),
      bgNav: c('bg-nav'),
      bgHover: c('bg-hover'),
      bgSelected: c('bg-selected'),
      chipBg: c('chip-bg'),
      chipText: c('chip-text'),
      fillSuccess: c('fill-success'),
      fillWarning: c('fill-warning'),
      fillNeutral: c('fill-neutral'),
      textOnNeutral: c('text-on-neutral'),
      textOnSuccess: c('text-on-success'),
      warningText: c('warning-text'),
      errorText: c('error-text'),
      errorBg: c('error-bg'),
      errorBorder: c('error-border'),
      successBorder: c('success-border'),
      primaryOutline: c('primary-outline'),
      scrim: c('scrim'),
    },
  };
}

/** 타이포 스케일 — MUI variant 이름에 토큰을 맞춘다(h5 = page-title · h6 = panel-title · body1 = body). */
function typography() {
  return {
    fontFamily: fontFamily.sans,
    fontSize: 13,
    h1: { fontSize: 22, fontWeight: 600, lineHeight: 1.3 },
    h2: { fontSize: 20, fontWeight: 600, lineHeight: 1.3 },
    h3: { fontSize: 18, fontWeight: 600, lineHeight: 1.3 },
    h4: { fontSize: 17, fontWeight: 600, lineHeight: 1.3 },
    h5: { ...type('page-title'), lineHeight: 1.35 },
    h6: { ...type('panel-title'), lineHeight: 1.35 },
    subtitle1: { ...type('body-strong'), lineHeight: 1.5 },
    subtitle2: { ...type('label'), lineHeight: 1.5 },
    body1: type('body'),
    body2: { fontSize: px(typeStyle.label.fontSize), fontWeight: 400, lineHeight: 1.5 },
    caption: type('caption'),
    overline: { ...type('table-head'), lineHeight: 1.5, textTransform: 'uppercase' as const },
    button: { ...type('button'), lineHeight: 1.4, textTransform: 'none' as const },
    help: type('help'),
    kpi: { ...type('kpi-value'), fontVariantNumeric: 'tabular-nums' },
    tag: { ...type('tag'), lineHeight: 1.4 },
    badge: { ...type('badge'), lineHeight: 1.4 },
    micro: { ...type('micro'), lineHeight: 1.4, textTransform: 'uppercase' as const },
    code: { ...type('code'), fontFamily: MONO_FONT, lineHeight: 1.5 },
  };
}

/** 입력 · 버튼 · 칩 · 메뉴 — 컨트롤 치수. */
function controls(lang: SupportedLanguage): Theme['components'] {
  return {
    MuiButton: {
      defaultProps: { size: 'small', disableElevation: true },
      styleOverrides: {
        root: { padding: '6px 13px', minWidth: 0, borderRadius: R.sm, whiteSpace: 'nowrap' },
        sizeSmall: { padding: '6px 13px', fontSize: px(typeStyle.button.fontSize) },
        sizeMedium: { padding: '7px 16px' },
        startIcon: { marginRight: SP['1.5'] },
        endIcon: { marginLeft: SP['1.5'] },
      },
      // 회색 외곽선 = 보조 액션(「편집」 「취소」 「교체」) — `variant="outlined" color="inherit"` 하나(규칙 38 · 39).
      variants: [
        {
          props: { variant: 'outlined', color: 'inherit' },
          style: ({ theme }) => ({
            color: theme.palette.text.secondary,
            borderColor: theme.palette.divider,
            fontSize: px(typeStyle.label.fontSize),
            padding: '6px 14px',
            '&:hover': { borderColor: theme.palette.text.secondary, backgroundColor: theme.palette.action.hover },
          }),
        },
      ],
    },
    MuiIconButton: {
      defaultProps: { size: 'small' },
      styleOverrides: {
        sizeSmall: { padding: SP['0.5'], borderRadius: R.md, '& .MuiSvgIcon-root': { fontSize: 20 } },
      },
    },
    MuiToggleButtonGroup: { defaultProps: { size: 'small' } },
    MuiToggleButton: {
      styleOverrides: {
        root: ({ theme }) => ({
          textTransform: 'none',
          fontSize: px(typeStyle.label.fontSize),
          fontWeight: 600,
          padding: '5px 10px',
          // 고른 칸 = 고른 필터 칩과 같은 꼴(옅은 primary 바탕 + primary 글자 · 규칙 39 · #212 리뷰 R7).
          '&.Mui-selected, &.Mui-selected:hover': {
            backgroundColor: theme.palette.probe.bgSelected,
            color: theme.palette.primary.main,
          },
        }),
      },
    },
    MuiTextField: { defaultProps: { size: 'small' } },
    MuiFormControl: { defaultProps: { size: 'small' } },
    MuiAutocomplete: {
      defaultProps: { size: 'small' },
      styleOverrides: {
        inputRoot: { '&.MuiInputBase-sizeSmall': { paddingTop: 4, paddingBottom: 4 } },
        paper: ({ theme }) => ({ borderRadius: R.md, boxShadow: shadow['shadow-popover'], border: `1px solid ${theme.palette.divider}` }),
        option: { minHeight: SZ.menuItem, fontSize: px(typeStyle.label.fontSize) },
      },
    },
    MuiInputBase: {
      styleOverrides: {
        root: { fontSize: px(typeStyle.body.fontSize) },
        // placeholder 는 값보다 확실히 옅게 — 다크에서 기본 불투명도로는 값처럼 보였다.
        input: ({ theme }) => ({ height: '1.5em', '&::placeholder': { color: theme.palette.text.disabled, opacity: 1 } }),
      },
    },
    MuiOutlinedInput: {
      // 라벨은 칸 위에 선다(TASK-189 A8) — 외곽선의 라벨 틈을 두지 않는다.
      defaultProps: { notched: false },
      styleOverrides: {
        root: ({ theme }) => ({
          borderRadius: R.sm,
          backgroundColor: theme.palette.background.paper,
          // 글자 단위(㎏ · mm · 분)는 오른쪽 회색 셀이고 값은 오른쪽 끝에 선다(시안 `unitTag` · 규칙 36).
          [`&:has(> ${UNIT_ADORNMENT})`]: { paddingRight: 0, '& input': { textAlign: 'right' } },
        }),
        // 34px = 7.5 + 19(=1.5em of 13px) + 7.5 — 폼 입력 · 셀렉트(`control-height`).
        inputSizeSmall: { padding: '7.5px 10px', height: (SZ.control - 15) / 1 },
        multiline: { padding: 0 },
        // 라벨 틈(legend)을 숨겨도 fieldset 은 제 자리(top -5px)에 남아 테두리가 입력보다 5px 위로 떴다.
        notchedOutline: ({ theme }) => ({ top: 0, borderColor: theme.palette.divider, '& legend': { display: 'none' } }),
      },
    },
    MuiInputAdornment: {
      styleOverrides: {
        positionEnd: ({ theme }) => ({
          [`&${UNIT_ADORNMENT}`]: {
            alignSelf: 'stretch',
            height: 'auto',
            maxHeight: 'none',
            margin: `0 0 0 ${SP['2']}px`,
            padding: '0 10px',
            borderLeft: `1px solid ${theme.palette.divider}`,
            borderRadius: `0 ${R.sm}px ${R.sm}px 0`,
            backgroundColor: theme.palette.probe.bgSubtle,
            '& .MuiTypography-root': { ...type('label'), fontWeight: 600, color: theme.palette.text.secondary },
          },
        }),
      },
    },
    MuiInputLabel: {
      // 라벨 = 칸 위(12.5 / 600 · 시안 `dlgLabel`) — 떠 있는 라벨이 첫 칸에서 잘리고 칸마다 간격이 갈리던 자리.
      defaultProps: { shrink: true },
      styleOverrides: {
        root: ({ theme }) => ({
          ...type('label'),
          fontWeight: 600,
          color: theme.palette.text.secondary,
          position: 'relative',
          transform: 'none',
          marginBottom: SP['1.5'],
          maxWidth: '100%',
          '&.Mui-focused': { color: theme.palette.text.secondary },
          '&.Mui-error': { color: theme.palette.error.main },
        }),
      },
    },
    MuiFormHelperText: {
      styleOverrides: {
        root: ({ theme }) => ({ ...type('help'), color: theme.palette.probe.textFaint, margin: `${SP['0.5']}px 0 0` }),
      },
    },
    MuiFormLabel: {
      styleOverrides: {
        root: ({ theme }) => ({
          fontSize: px(typeStyle.body.fontSize),
          // 필수 = 별표가 아니라 글자 태그(시안 `reqMark`).
          '&.Mui-required::after': {
            // 대체 텍스트 "" — 보이는 태그일 뿐 접근성 이름(「배경」)에는 섞이지 않는다.
            content: `"${REQUIRED_TAG[lang]}" / ""`,
            marginLeft: SP['1.5'],
            padding: '0 4px',
            fontSize: 10,
            fontWeight: 700,
            lineHeight: 1.5,
            color: theme.palette.primary.main,
            border: `1px solid ${theme.palette.primary.main}`,
            borderRadius: R.xs,
          },
        }),
        asterisk: { display: 'none' },
      },
    },
    MuiFormControlLabel: {
      styleOverrides: {
        root: {
          // 폼 안 스위치 행 = 라벨 왼쪽 · 스위치 오른쪽(시안 `switchRow`) — 다이얼로그와 편집 중인 카드(`probe-form`).
          '.MuiDialogContent-root &:has(.MuiSwitch-root), .probe-form &:has(.MuiSwitch-root)': {
            flexDirection: 'row-reverse',
            justifyContent: 'space-between',
            width: '100%',
            marginLeft: 0,
            marginRight: 0,
          },
        },
        label: { fontSize: px(typeStyle.body.fontSize) },
      },
    },
    MuiCheckbox: { defaultProps: { size: 'small' } },
    MuiRadio: { defaultProps: { size: 'small' } },
    MuiSwitch: { defaultProps: { size: 'small' } },
    MuiSelect: { styleOverrides: { icon: { right: 6 } } },
    MuiMenuItem: {
      styleOverrides: {
        root: {
          minHeight: SZ.menuItem,
          fontSize: px(typeStyle.label.fontSize),
          fontWeight: 500,
          padding: '6px 12px',
          '&.Mui-selected': { fontWeight: 600 },
        },
      },
    },
    MuiChip: {
      defaultProps: { size: 'small' },
      styleOverrides: {
        root: ({ theme }) => ({
          fontWeight: typeStyle.chip.fontWeight,
          // 중립 태그(능력 · 종류) — `chip-bg` / `chip-text`. 상태 칩은 색 프롭이 채움을 정한다.
          '&.MuiChip-filledDefault': { backgroundColor: theme.palette.probe.chipBg, color: theme.palette.probe.chipText },
          '&.MuiChip-filledSuccess': { backgroundColor: theme.palette.probe.fillSuccess, color: theme.palette.probe.textOnSuccess },
          '&.MuiChip-filledWarning': { backgroundColor: theme.palette.probe.fillWarning, color: theme.palette.warning.contrastText },
          // 고른 필터 칩 · 건수 배지 — 채움이 아니라 옅은 primary 바탕 + primary 외곽선(TASK-189 A1).
          '&.MuiChip-outlinedPrimary': { backgroundColor: theme.palette.probe.bgSelected },
        }),
        sizeSmall: { height: SZ.chip, fontSize: px(typeStyle.chip.fontSize), borderRadius: R.pill },
        labelSmall: { paddingLeft: 9, paddingRight: 9 },
        iconSmall: { fontSize: 14, marginLeft: 6, marginRight: -4 },
        deleteIconSmall: { fontSize: 14, marginRight: 4 },
      },
    },
    MuiBadge: {
      styleOverrides: {
        badge: { ...type('badge'), height: 18, minWidth: 18, padding: '0 5px', borderRadius: 9 },
      },
    },
    MuiPagination: { defaultProps: { size: 'small' } },
    MuiTooltip: {
      // 툴팁은 사유 · 설명 문장뿐이다(규칙 4) — 상호작용을 끄면 포인터가 툴팁 위로 옮겨 가도 닫혀서
      // 아래 열린 메뉴(포트 소유 설비 콤보)를 가리지 않는다.
      defaultProps: { disableInteractive: true },
      styleOverrides: { tooltip: { fontSize: px(typeStyle.help.fontSize), padding: '5px 8px', borderRadius: R.sm } },
    },
  };
}

/** 면 · 표 · 다이얼로그 — 패널 = paper + 1px 테두리, 그림자는 떠 있는 것(다이얼로그 · 메뉴 · 드로어)에만. */
// DataGrid 의 styleOverrides 콜백은 `BaseTheme` 을 준다 — 팔레트만 받는 헬퍼로 둘 다 받는다.
type Themed = Pick<Theme, 'palette'>;
function surfaces(): Theme['components'] {
  const head = (theme: Themed) => ({
    ...type('table-head'),
    color: theme.palette.probe.textFaint,
    backgroundColor: theme.palette.probe.bgSubtle,
  });
  const selectedRow = (theme: Themed) => ({
    backgroundColor: theme.palette.probe.bgSelected,
    boxShadow: `inset ${SZ.selectBar}px 0 0 ${theme.palette.primary.main}`,
  });
  return {
    MuiCssBaseline: {
      styleOverrides: (theme) => ({
        // Chrome paints autofilled inputs with its own blue; repaint with the paper colour so the
        // outlined label stays legible (it is not a code regression — it appears with saved credentials).
        'input:-webkit-autofill, input:-webkit-autofill:hover, input:-webkit-autofill:focus, input:-webkit-autofill:active':
          {
            WebkitBoxShadow: `0 0 0 100px ${theme.palette.background.paper} inset`,
            WebkitTextFillColor: theme.palette.text.primary,
            caretColor: theme.palette.text.primary,
            transition: 'background-color 9999s ease-out 0s',
          },
      }),
    },
    MuiPaper: {
      styleOverrides: {
        root: { backgroundImage: 'none' },
        rounded: { borderRadius: R.lg },
        elevation1: ({ theme }) => ({ boxShadow: 'none', border: `1px solid ${theme.palette.divider}` }),
      },
    },
    MuiCard: { defaultProps: { variant: 'outlined' } },
    MuiCardHeader: {
      styleOverrides: {
        root: { padding: '14px 16px' },
        title: type('panel-title'),
        subheader: ({ theme }) => ({ ...type('caption'), color: theme.palette.text.secondary }),
      },
    },
    MuiCardContent: { styleOverrides: { root: { padding: SP['4'], '&:last-child': { paddingBottom: SP['4'] } } } },
    MuiAppBar: {
      defaultProps: { elevation: 0, color: 'default' },
      styleOverrides: {
        root: ({ theme }) => ({ backgroundColor: theme.palette.background.paper, borderBottom: `1px solid ${theme.palette.divider}` }),
      },
    },
    MuiTabs: { styleOverrides: { root: { minHeight: 40 } } },
    MuiTab: {
      styleOverrides: {
        root: { minHeight: 40, minWidth: 0, padding: '10px 12px', ...type('body-strong'), textTransform: 'none' },
      },
    },
    MuiTable: { defaultProps: { size: 'small' } },
    MuiTableCell: {
      styleOverrides: {
        root: ({ theme }) => ({ borderBottomColor: theme.palette.probe.borderSoft, padding: '9px 16px', fontSize: px(typeStyle.body.fontSize) }),
        sizeSmall: { padding: '9px 16px' },
        head: ({ theme }) => ({ ...head(theme), padding: '10px 16px', borderBottomColor: theme.palette.divider }),
      },
    },
    MuiTableRow: { styleOverrides: { root: ({ theme }) => ({ '&.Mui-selected, &.Mui-selected:hover': selectedRow(theme) }) } },
    MuiTablePagination: {
      styleOverrides: {
        root: ({ theme }) => ({ borderTop: `1px solid ${theme.palette.divider}` }),
        toolbar: { minHeight: 40, paddingLeft: SP['4'], paddingRight: SP['2'] },
        selectLabel: { ...type('caption'), margin: 0 },
        displayedRows: { ...type('caption'), margin: 0, fontVariantNumeric: 'tabular-nums' },
        select: { fontSize: px(typeStyle.caption.fontSize) },
      },
    },
    MuiDataGrid: {
      // 행 높이는 전 목록 공통 48(Master #212) — 두 줄 셀(이름 + 보조줄)이 숨 쉴 자리를 갖고, 표마다 리듬이
      // 갈리지 않는다. 머리는 36 그대로.
      defaultProps: { density: 'standard', rowHeight: 48, columnHeaderHeight: 36 },
      styleOverrides: {
        root: ({ theme }) => ({
          fontSize: px(typeStyle.body.fontSize),
          backgroundColor: theme.palette.background.paper,
          '--DataGrid-containerBackground': theme.palette.probe.bgSubtle,
          '--DataGrid-rowBorderColor': theme.palette.probe.borderSoft,
          // 행을 누르면 셀 하나에 파란 상자가 남아 행 절반만 고른 것처럼 보였다 — 표시는 키보드 포커스에만.
          '& .MuiDataGrid-cell:focus, & .MuiDataGrid-cell:focus-within, & .MuiDataGrid-columnHeader:focus, & .MuiDataGrid-columnHeader:focus-within':
            { outline: 'none' },
          '& .MuiDataGrid-cell:focus-visible, & .MuiDataGrid-columnHeader:focus-visible': {
            outline: `2px solid ${theme.palette.primary.main}`,
            outlineOffset: -2,
          },
          '& .MuiDataGrid-columnSeparator': { color: 'transparent' },
          // 마지막 열의 구분선이 5px 밖으로 나가 모든 목록에 가로 스크롤이 생겼다.
          '& .MuiDataGrid-columnHeader:last-of-type .MuiDataGrid-columnSeparator': { display: 'none' },
          '& .MuiDataGrid-columnHeaders, & .MuiDataGrid-columnHeader': { backgroundColor: theme.palette.probe.bgSubtle },
          '& .MuiDataGrid-columnHeaderTitle': { ...head(theme), backgroundColor: 'transparent' },
          '& .MuiDataGrid-row.Mui-selected, & .MuiDataGrid-row.Mui-selected:hover': selectedRow(theme),
          // 글자 셀은 줄 높이로 가운데에 서지만 `renderCell` 이 넣은 블록(`Typography` 등)은 제 줄 높이로
          // 셀 위에 붙는다 — 요소를 든 셀은 flex 로 세로 가운데 · 열 정렬을 따른다(TASK-189 · Master #212).
          '& .MuiDataGrid-cell:has(> *)': { display: 'flex', alignItems: 'center' },
          '& .MuiDataGrid-cell:has(> *) > *': { minWidth: 0 },
          '& .MuiDataGrid-cell--textRight:has(> *)': { justifyContent: 'flex-end' },
          '& .MuiDataGrid-cell--textCenter:has(> *)': { justifyContent: 'center' },
          '& .MuiDataGrid-footerContainer': { minHeight: 40, borderTop: `1px solid ${theme.palette.divider}` },
          '& .MuiTablePagination-root': { borderTop: 0 },
        }),
      },
    },
    MuiListItemText: {
      styleOverrides: {
        primary: { fontSize: px(typeStyle['body-strong'].fontSize), fontWeight: 500 },
        secondary: type('help'),
      },
    },
    MuiListItemButton: {
      styleOverrides: {
        root: ({ theme }) => ({ borderRadius: R.md, '&.Mui-selected, &.Mui-selected:hover': selectedRow(theme) }),
      },
    },
    MuiBreadcrumbs: {
      styleOverrides: {
        root: { fontSize: px(typeStyle.body.fontSize) },
        separator: ({ theme }) => ({ color: theme.palette.text.secondary, marginLeft: 6, marginRight: 6 }),
      },
    },
    MuiDialog: {
      styleOverrides: {
        root: ({ theme }) => ({ '& .MuiBackdrop-root': { backgroundColor: theme.palette.probe.scrim } }),
        paper: { borderRadius: R.xl, boxShadow: shadow['shadow-dialog'] },
        // 추가 다이얼로그 440 · 폼 560(요청 25 답 2).
        paperWidthXs: { maxWidth: 440 },
        paperWidthSm: { maxWidth: 560 },
      },
    },
    MuiDialogTitle: { styleOverrides: { root: { ...type('page-title'), padding: '18px 20px 12px' } } },
    // 머리 바로 아래 본문의 위 여백을 0 으로 두면 첫 칸의 떠 있는 라벨이 스크롤 영역에 잘린다(Master #212) —
    // 구분선 있는 본문은 위아래 16 · 없는 본문도 8 은 남긴다.
    MuiDialogContent: {
      styleOverrides: {
        root: { padding: '8px 20px 16px', '.MuiDialogTitle-root + &': { paddingTop: 8 } },
        dividers: { padding: '16px 20px' },
      },
    },
    MuiDialogContentText: { styleOverrides: { root: { fontSize: px(typeStyle.label.fontSize) } } },
    MuiDialogActions: {
      styleOverrides: {
        root: ({ theme }) => ({
          padding: '13px 20px',
          gap: SP['2'],
          borderTop: `1px solid ${theme.palette.probe.borderSoft}`,
          backgroundColor: theme.palette.probe.bgSubtle,
          '& > :not(:first-of-type)': { marginLeft: 0 },
        }),
      },
    },
    MuiMenu: {
      styleOverrides: { paper: ({ theme }) => ({ borderRadius: R.md, boxShadow: shadow['shadow-popover'], border: `1px solid ${theme.palette.divider}` }) },
    },
    MuiPopover: {
      styleOverrides: { paper: ({ theme }) => ({ borderRadius: R.md, boxShadow: shadow['shadow-popover'], border: `1px solid ${theme.palette.divider}` }) },
    },
    MuiDrawer: {
      styleOverrides: { paperAnchorRight: { boxShadow: shadow['shadow-drawer'] } },
    },
    MuiAlert: {
      styleOverrides: {
        root: { fontSize: px(typeStyle.label.fontSize), borderRadius: R.md, padding: '6px 12px', alignItems: 'center' },
        message: { padding: '4px 0' },
        icon: { padding: '4px 0', fontSize: 18 },
        standardError: ({ theme }) => ({
          backgroundColor: theme.palette.probe.errorBg,
          color: theme.palette.probe.errorText,
          border: `1px solid ${theme.palette.probe.errorBorder}`,
          '& .MuiAlert-icon': { color: theme.palette.error.main },
        }),
        standardSuccess: ({ theme }) => ({
          backgroundColor: alpha(theme.palette.success.main, 0.1),
          color: theme.palette.text.primary,
          border: `1px solid ${theme.palette.probe.successBorder}`,
        }),
        standardWarning: ({ theme }) => ({
          backgroundColor: alpha(theme.palette.warning.main, 0.12),
          color: theme.palette.probe.warningText,
          border: `1px solid ${alpha(theme.palette.warning.main, 0.35)}`,
        }),
        standardInfo: ({ theme }) => ({
          backgroundColor: alpha(theme.palette.primary.main, 0.08),
          color: theme.palette.primary.main,
          border: `1px solid ${theme.palette.probe.primaryOutline}`,
        }),
      },
    },
    MuiTypography: {
      defaultProps: {
        variantMapping: { help: 'span', kpi: 'span', tag: 'span', badge: 'span', micro: 'span', code: 'span' },
      },
    },
  };
}

function themeOptions(mode: PaletteMode, lang: SupportedLanguage) {
  return {
    palette: palette(mode),
    typography: typography(),
    shape: { borderRadius: R.sm },
    components: { ...controls(lang), ...surfaces() },
  };
}

/** 「1–20 / 48」 — 시안의 언어 중립 표기. MUI 로케일(koKR 포함)은 「of」를 남기므로 로케일 **뒤에** 얹는다. */
const displayedRows = ({ from, to, count }: { from: number; to: number; count: number }) =>
  `${from}–${to} / ${count < 0 ? `${to}+` : count}`;
const PAGINATION_TEXT = {
  components: {
    MuiTablePagination: { defaultProps: { labelDisplayedRows: displayedRows } },
    MuiDataGrid: { defaultProps: { localeText: { paginationDisplayedRows: displayedRows } } },
  },
};

/** 모드 + 언어로 테마 생성 — MUI 코어 로케일과 DataGrid 로케일을 함께 넣는다(페이지네이션 문구가 한국어로 선다). */
export function createAppTheme(mode: PaletteMode, lang: SupportedLanguage = 'ko'): Theme {
  return createTheme(themeOptions(mode, lang), MUI_LOCALES[lang] ?? koKR, GRID_LOCALES[lang] ?? gridKoKR, PAGINATION_TEXT);
}

export { R as themeRadius, SP as themeSpace, SZ as themeSize };
