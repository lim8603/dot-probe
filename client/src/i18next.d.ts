import 'i18next';
import type { defaultNS, resources } from './i18n';

/**
 * t() 키 타입 안전 (react-i18next 타입 증강).
 * ko 리소스를 기준 스키마로 사용 — 존재하지 않는 키/네임스페이스는 컴파일 에러.
 */
declare module 'i18next' {
  interface CustomTypeOptions {
    defaultNS: typeof defaultNS;
    resources: (typeof resources)['ko'];
  }
}
