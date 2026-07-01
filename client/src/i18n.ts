import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';

import koCommon from './locales/ko/common.json';
import koFleet from './locales/ko/fleet.json';
import koAuth from './locales/ko/auth.json';
import enCommon from './locales/en/common.json';
import enFleet from './locales/en/fleet.json';
import enAuth from './locales/en/auth.json';
import zhCommon from './locales/zh/common.json';
import zhFleet from './locales/zh/fleet.json';
import zhAuth from './locales/zh/auth.json';

/**
 * i18n 초기화 (ui_spec §7.2) — react-i18next, 한/영/중, 기본 한국어.
 *
 * 네임스페이스는 뷰 단위로 분리한다(common + 뷰별). Slice 0 은 common/fleet 만 두고,
 * 새 뷰(solution/robot/analysis/layout)는 해당 뷰 착수 시 네임스페이스를 추가한다.
 */
export const SUPPORTED_LANGUAGES = ['ko', 'en', 'zh'] as const;
export type SupportedLanguage = (typeof SUPPORTED_LANGUAGES)[number];

/** 언어 선택기 표시 라벨. */
export const LANGUAGE_LABELS: Record<SupportedLanguage, string> = {
  ko: '한국어',
  en: 'English',
  zh: '中文',
};

export const defaultNS = 'common';

export const resources = {
  ko: { common: koCommon, fleet: koFleet, auth: koAuth },
  en: { common: enCommon, fleet: enFleet, auth: enAuth },
  zh: { common: zhCommon, fleet: zhFleet, auth: zhAuth },
} as const;

void i18n.use(initReactI18next).init({
  resources,
  lng: 'ko',
  fallbackLng: 'ko',
  supportedLngs: SUPPORTED_LANGUAGES,
  ns: ['common', 'fleet', 'auth'],
  defaultNS,
  interpolation: { escapeValue: false }, // React 가 XSS 를 방지하므로 이스케이프 불필요
});

export default i18n;
