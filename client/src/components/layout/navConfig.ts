import { Analytics, Apps, Hub, Settings, type SvgIconComponent } from '@mui/icons-material';
import type { Permission } from '../../features/auth/rbac';

/** 사이드 네비게이션 최상위 항목 (ui_spec §2.1, §2.2). */
export interface NavItem {
  /** common:nav.<key> 라벨 키 */
  key: 'solutions' | 'fleet' | 'analysis' | 'settings';
  path: string;
  /** 접근에 필요한 권한(미지정 시 인증만) */
  permission?: Permission;
  Icon: SvgIconComponent;
}

export const NAV_ITEMS: NavItem[] = [
  { key: 'solutions', path: '/solutions', permission: 'solution:read', Icon: Apps },
  { key: 'fleet', path: '/fleet', permission: 'fleet:read', Icon: Hub },
  { key: 'analysis', path: '/analysis', permission: 'analysis:read', Icon: Analytics },
  { key: 'settings', path: '/settings', Icon: Settings },
];
