import 'i18next';
import type { defaultNS, resources } from './i18n';

/**
 * Type-safe `t()` keys through react-i18next type augmentation.
 * The ko resources are the reference schema: an unknown key or namespace is a compile error.
 */
declare module 'i18next' {
  interface CustomTypeOptions {
    defaultNS: typeof defaultNS;
    resources: (typeof resources)['ko'];
  }
}
