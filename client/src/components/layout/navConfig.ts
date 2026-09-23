import {
  Apartment,
  Assignment,
  BarChart,
  Bolt,
  Bookmarks,
  Build,
  Compare,
  FormatListBulleted,
  Group,
  Inventory2,
  Layers,
  Map as MapIcon,
  Monitor,
  Navigation,
  Public,
  Repeat,
  RocketLaunch,
  Settings,
  SmartToy,
  Protocol,
} from '../icons';
import type { SvgIconProps } from '@mui/material';
import type { ComponentType } from 'react';
import type { Permission } from '../../features/auth/rbac';

/**
 * SideNav 4섹션 트리 (ui_spec §2.1, ia_map §3 — TASK-141 확정 IA + TASK-066 ②-a).
 *
 * 운영 / 솔루션 / 시뮬레이션 / 기준정보 — 섹션 헤더는 비클릭 라벨, 전 항목 동일 뎁스.
 * 라우트는 TASK-058A 에서 확정된 `/master/*` 프리픽스(IA-Q4).
 *
 * 시뮬레이션은 네 번째 **접근모드**다: 세계에 가짜 입력을 넣어 본다. 운영이
 * 일어나는 일을 다루는 데 반해 여기는 일어나게 만드는 일을 다루고, 그 구분은
 * 안전 경계다 — 결함 주입이 운영 화면에 있으면 실사이트에서 눌린다.
 */

/** SideNav 항목 키 — `common:nav.<key>` 라벨과 1:1 (타입 안전 t() 용 리터럴 유니언). */
export type NavKey =
  | 'fleet'
  | 'rules'
  | 'analysis'
  | 'solutions'
  | 'compare'
  | 'deploy'
  | 'orderSim'
  | 'robotSim'
  | 'environment'
  | 'organizations'
  | 'users'
  | 'backgrounds'
  | 'robots'
  | 'equipments'
  | 'protocols'
  | 'payloads'
  | 'workInstructions'
  | 'jobTemplates'
  | 'swPackages'
  | 'settings';

export interface NavItem {
  /** `common:nav.<key>` 라벨 키 */
  key: NavKey;
  path: string;
  /** 접근에 필요한 권한(미지정 시 인증만) */
  permission?: Permission;
  /** 아이콘 — `components/icons` 배럴이 유일한 출처(변형 선택은 거기서 한다). */
  Icon: ComponentType<SvgIconProps>;
}

export interface NavSection {
  /** `common:nav.section.<key>` 라벨 키 */
  key: 'operations' | 'solutions' | 'simulation' | 'master' | 'system';
  items: NavItem[];
}

export const NAV_SECTIONS: NavSection[] = [
  {
    key: 'operations',
    items: [
      { key: 'fleet', path: '/fleet', permission: 'fleet:read', Icon: Monitor },
      { key: 'rules', path: '/rules', permission: 'solution:read', Icon: Repeat },
      { key: 'analysis', path: '/analysis', permission: 'analysis:read', Icon: BarChart },
    ],
  },
  {
    key: 'solutions',
    items: [
      {
        key: 'solutions',
        path: '/solutions',
        permission: 'solution:read',
        Icon: FormatListBulleted,
      },
      { key: 'compare', path: '/solutions/compare', permission: 'solution:read', Icon: Compare },
      // 승격 항목은 없다 (B59 · Master #198) — 승격은 솔루션 상세의 게이트가 하고,
      // 시안이 이 자리에 그리려던 「승격 요청 대기열」은 전제인 승인 워크플로가
      // 폐지되면서(ADR-065 · UX 규칙 31) 담을 것이 없어졌다.
      { key: 'deploy', path: '/solutions/deploy', permission: 'solution:read', Icon: RocketLaunch },
    ],
  },
  {
    // 권한 없는 역할에겐 항목이 전부 걸러져 섹션 자체가 사라진다 — 비활성 자리
    // 표시자를 남기지 않는 것이 이 셸의 관용구다.
    key: 'simulation',
    items: [
      {
        key: 'orderSim',
        path: '/simulation/orders',
        permission: 'simulation:read',
        Icon: Bolt,
      },
      {
        // 맵이 로봇을 채워진 화살촉으로 그리므로 메뉴도 같은 도형을 든다
        // (대응표 §1·§7 — 시안 `navigation` 케이스가 맵 `navArrow` 와 같은 path).
        // 기준정보 `robots`(`SmartToy`)와 실루엣이 갈리는 것은 그 결과다: 접히면
        // 헤더가 사라지고 툴팁만 남아 같은 글리프는 구별되지 않는다(#137).
        key: 'robotSim',
        path: '/simulation/robots',
        permission: 'simulation:read',
        Icon: Navigation,
      },
      {
        key: 'environment',
        path: '/simulation/environment',
        permission: 'simulation:read',
        Icon: Public,
      },
    ],
  },
  {
    key: 'master',
    items: [
      {
        key: 'organizations',
        path: '/master/organizations',
        permission: 'solution:read',
        Icon: Apartment,
      },
      { key: 'users', path: '/master/users', permission: 'solution:read', Icon: Group },
      { key: 'backgrounds', path: '/master/backgrounds', permission: 'solution:read', Icon: MapIcon },
      { key: 'robots', path: '/master/robots', permission: 'solution:read', Icon: SmartToy },
      // 편집기의 설비 배치 도구(`editorTools.ts`)는 `Memory` 다 — 같은 낱말이지만
      // 여기는 **원장**(무엇을 등록했는지)이고 저기는 **맵에 놓는 액션 하나**라
      // 디자인이 의도적으로 갈랐다. 통일하지 말 것 (대응표 §1↔§4).
      { key: 'equipments', path: '/master/equipments', permission: 'solution:read', Icon: Build },
      // 규약 (ADR-063) — 설비 다음 (design-context §규약 기준정보 · icon-map `protocol`).
      { key: 'protocols', path: '/master/protocols', permission: 'solution:read', Icon: Protocol },
      { key: 'payloads', path: '/master/payloads', permission: 'solution:read', Icon: Inventory2 },
      {
        key: 'workInstructions',
        path: '/master/work-instructions',
        permission: 'solution:read',
        Icon: Assignment,
      },
      {
        key: 'jobTemplates',
        path: '/master/job-templates',
        permission: 'solution:read',
        Icon: Bookmarks,
      },
      { key: 'swPackages', path: '/master/sw-packages', permission: 'solution:read', Icon: Layers },
    ],
  },
  {
    // 시스템 — 솔루션 서버 전역 설정(시안 `AppShell` #191). 권한 없이 누구나 열고,
    // 고치는 것은 페이지가 `settings:write` 로 가른다(administrator 미만 = 읽기 전용).
    key: 'system',
    items: [{ key: 'settings', path: '/settings', Icon: Settings }],
  },
];

/** 경로에 가장 길게 맞는 메뉴 항목의 아이콘 — 미선택 자리가 제 메뉴 글리프를 든다(icon-map §20). */
export function navIconFor(pathname: string): ComponentType<SvgIconProps> | undefined {
  let best: NavItem | undefined;
  for (const item of NAV_SECTIONS.flatMap((section) => section.items)) {
    const hit = pathname === item.path || pathname.startsWith(`${item.path}/`);
    if (hit && (!best || item.path.length > best.path.length)) best = item;
  }
  return best?.Icon;
}
