import {
  Analytics,
  Apps,
  Badge,
  Bolt,
  CompareArrows,
  CorporateFare,
  Description,
  Hub,
  Inventory2,
  Map as MapIcon,
  Memory,
  PrecisionManufacturing,
  Public,
  Publish,
  RocketLaunch,
  Rule,
  Schema,
  SmartToy,
  ViewInAr,
} from '@mui/icons-material';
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
  | 'promote'
  | 'deploy'
  | 'orderSim'
  | 'robotSim'
  | 'environment'
  | 'organizations'
  | 'users'
  | 'backgrounds'
  | 'robots'
  | 'equipments'
  | 'payloads'
  | 'workInstructions'
  | 'jobTemplates'
  | 'swPackages';

export interface NavItem {
  /** `common:nav.<key>` 라벨 키 */
  key: NavKey;
  path: string;
  /** 접근에 필요한 권한(미지정 시 인증만) */
  permission?: Permission;
  /** MUI 아이콘 또는 같은 props 를 받는 커스텀 아이콘(`BotAmrIcon`). */
  Icon: ComponentType<SvgIconProps>;
}

export interface NavSection {
  /** `common:nav.section.<key>` 라벨 키 */
  key: 'operations' | 'solutions' | 'simulation' | 'master';
  items: NavItem[];
}

export const NAV_SECTIONS: NavSection[] = [
  {
    key: 'operations',
    items: [
      { key: 'fleet', path: '/fleet', permission: 'fleet:read', Icon: Hub },
      { key: 'rules', path: '/rules', permission: 'solution:read', Icon: Rule },
      { key: 'analysis', path: '/analysis', permission: 'analysis:read', Icon: Analytics },
    ],
  },
  {
    key: 'solutions',
    items: [
      { key: 'solutions', path: '/solutions', permission: 'solution:read', Icon: Apps },
      {
        key: 'compare',
        path: '/solutions/compare',
        permission: 'solution:read',
        Icon: CompareArrows,
      },
      { key: 'promote', path: '/solutions/promote', permission: 'solution:read', Icon: Publish },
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
        // 기준정보 `robots` 와 아이콘이 같으면(둘 다 `SmartToy`) 접힌 레일에서
        // 구별되지 않는다 — 헤더가 사라지고 툴팁만 남기 때문(#137).
        // 로봇 글리프를 다시 찾지 않는다: 글리프는 하나뿐인데 두 곳이 원한 것이
        // 충돌의 원인이었다. 이 섹션은 이미 문자 그대로가 아니고(오더=`Bolt` 박동 ·
        // 환경=`Public` 세계) 이 화면이 다루는 것도 한 대가 아니라 **불러내는 N대**다.
        key: 'robotSim',
        path: '/simulation/robots',
        permission: 'simulation:read',
        Icon: ViewInAr,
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
        Icon: CorporateFare,
      },
      { key: 'users', path: '/master/users', permission: 'solution:read', Icon: Badge },
      { key: 'backgrounds', path: '/master/backgrounds', permission: 'solution:read', Icon: MapIcon },
      { key: 'robots', path: '/master/robots', permission: 'solution:read', Icon: SmartToy },
      {
        key: 'equipments',
        path: '/master/equipments',
        permission: 'solution:read',
        Icon: PrecisionManufacturing,
      },
      { key: 'payloads', path: '/master/payloads', permission: 'solution:read', Icon: Inventory2 },
      {
        key: 'workInstructions',
        path: '/master/work-instructions',
        permission: 'solution:read',
        Icon: Description,
      },
      {
        key: 'jobTemplates',
        path: '/master/job-templates',
        permission: 'solution:read',
        Icon: Schema,
      },
      { key: 'swPackages', path: '/master/sw-packages', permission: 'solution:read', Icon: Memory },
    ],
  },
];
