import {
  Apartment,
  Assignment,
  BarChart,
  Bolt,
  Bookmarks,
  Build,
  Compare,
  Dns,
  FormatListBulleted,
  Group,
  Inventory2,
  Label,
  Layers,
  Map as MapIcon,
  Monitor,
  Navigation,
  Public,
  Settings,
  SmartToy,
  Protocol,
} from '../icons';
import type { SvgIconProps } from '@mui/material';
import type { ComponentType } from 'react';
import type { Role } from '../../features/auth/authTypes';
import { hasPermission, type Permission } from '../../features/auth/rbac';

/**
 * SideNav section tree, by what a person looks for: running the floor, building a line, its assets, the
 * work, and the system. Every item sits at the same depth, and its name says what it is without the
 * header, as the collapsed menu shows none. No section holds one item alone. Addresses do not follow
 * the sections. See `ia_map.md`.
 *
 * Simulation feeds made-up orders into the world, so it stands with building a line and not with
 * running one; the server refuses it for a solution that is not a draft.
 */

/** SideNav item key, 1:1 with the `common:nav.<key>` label (a literal union for type-safe `t()`). */
export type NavKey =
  | 'fleet'
  | 'analysis'
  | 'solutions'
  | 'compare'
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
  | 'payloadTags'
  | 'workInstructions'
  | 'jobTemplates'
  | 'swPackages'
  | 'settings'
  | 'fleetPairs';

export interface NavItem {
  /** `common:nav.<key>` label key. */
  key: NavKey;
  path: string;
  /** Permission required for access (login only when omitted). */
  permission?: Permission;
  /** Icon; the `components/icons` barrel is the only source (it picks the variant). */
  Icon: ComponentType<SvgIconProps>;
  /**
   * Kept out of this release: the menu leaves it out and its address sends a visitor to the main
   * screen. The route and the screen stay, so dropping the flag brings the entry back.
   */
  unreleased?: true;
}

export interface NavSection {
  /** `common:nav.section.<key>` label key. */
  key: 'operations' | 'design' | 'assets' | 'work' | 'system';
  items: NavItem[];
}

export const NAV_SECTIONS: NavSection[] = [
  {
    key: 'operations',
    items: [
      { key: 'fleet', path: '/fleet', permission: 'fleet:read', Icon: Monitor },
      // No rules entry: standing order rules are the order simulation's schedules.
      { key: 'analysis', path: '/analysis', permission: 'analysis:read', Icon: BarChart },
    ],
  },
  {
    key: 'design',
    items: [
      // No promote entry: promotion happens at the gate in solution detail, and a promotion request
      // queue has nothing to hold without an approval workflow. See ADR-065. No deploy entry either:
      // the software screen, the order dialog's update tab and solution detail already deploy.
      { key: 'solutions', path: '/solutions', permission: 'solution:read', Icon: FormatListBulleted },
      { key: 'compare', path: '/solutions/compare', permission: 'solution:read', Icon: Compare, unreleased: true },
      { key: 'backgrounds', path: '/master/backgrounds', permission: 'solution:read', Icon: MapIcon },
      // Named after simulation as a whole, though it holds orders alone so far: robots and the
      // environment are to join it as tabs, and the name is not to change then.
      { key: 'orderSim', path: '/simulation/orders', permission: 'simulation:read', Icon: Bolt },
      { key: 'robotSim', path: '/simulation/robots', permission: 'simulation:read', Icon: Navigation, unreleased: true },
      { key: 'environment', path: '/simulation/environment', permission: 'simulation:read', Icon: Public, unreleased: true },
    ],
  },
  {
    key: 'assets',
    items: [
      { key: 'robots', path: '/master/robots', permission: 'solution:read', Icon: SmartToy },
      // The editor's equipment placement tool uses `Memory`: the same word, but this is the **register**
      // (what was registered) and that is **one action placing it on the map**. The design split them on
      // purpose; do not unify.
      { key: 'equipments', path: '/master/equipments', permission: 'solution:read', Icon: Build },
      // Protocols follow equipment. See ADR-063.
      { key: 'protocols', path: '/master/protocols', permission: 'solution:read', Icon: Protocol },
    ],
  },
  {
    key: 'work',
    items: [
      // A template may name work instructions, yet one of fixed actions needs none, so it comes first.
      { key: 'jobTemplates', path: '/master/job-templates', permission: 'solution:read', Icon: Bookmarks },
      { key: 'workInstructions', path: '/master/work-instructions', permission: 'solution:read', Icon: Assignment },
      { key: 'payloads', path: '/master/payloads', permission: 'solution:read', Icon: Inventory2 },
      { key: 'payloadTags', path: '/master/payload-tags', permission: 'solution:read', Icon: Label },
    ],
  },
  {
    key: 'system',
    items: [
      { key: 'swPackages', path: '/master/sw-packages', permission: 'solution:read', Icon: Layers },
      // A pair is chosen by several solutions, not owned by one, so it is not reached from a
      // solution's detail. See ADR-082.
      { key: 'fleetPairs', path: '/fleet-pairs', permission: 'solution:read', Icon: Dns },
      { key: 'users', path: '/master/users', permission: 'solution:read', Icon: Group },
      { key: 'organizations', path: '/master/organizations', permission: 'solution:read', Icon: Apartment },
      // Solution server global settings. Anyone may open it; the page gates changes with
      // `settings:write` (read-only below administrator).
      { key: 'settings', path: '/settings', Icon: Settings },
    ],
  },
];

/** The entries of `section` that `role` sees in this release. */
export function navItemsFor(section: NavSection, role: Role | undefined): NavItem[] {
  return section.items.filter((item) => !item.unreleased && (!item.permission || hasPermission(role, item.permission)));
}

/**
 * Sections that start folded for `role` until it folds or unfolds one itself: what a role that changes
 * no definitions seldom opens. They are folded and not left out, as every role may read them.
 */
export function navSectionsFoldedFor(role: Role | undefined): NavSection['key'][] {
  return hasPermission(role, 'solution:write') ? [] : ['assets', 'work', 'system'];
}

/** Whether `pathname` is an entry kept out of this release, or a page under one. */
export function isUnreleasedPath(pathname: string): boolean {
  return NAV_SECTIONS.some((section) =>
    section.items.some(
      (item) => item.unreleased && (pathname === item.path || pathname.startsWith(`${item.path}/`)),
    ),
  );
}

/** Icon of the menu entry with the longest path match, so a no-selection slot shows its own menu glyph. */
export function navIconFor(pathname: string): ComponentType<SvgIconProps> | undefined {
  let best: NavItem | undefined;
  for (const item of NAV_SECTIONS.flatMap((section) => section.items)) {
    const hit = pathname === item.path || pathname.startsWith(`${item.path}/`);
    if (hit && (!best || item.path.length > best.path.length)) best = item;
  }
  return best?.Icon;
}

/**
 * Editors that take the whole window: no app bar, menu, breadcrumb or status bar, and left only by
 * their own close button. The map is the work surface there, and every exit goes through the editor's
 * unsaved-changes check; the app bar's alarm bell navigates without passing it.
 */
const FULL_SCREEN_PATHS = [/^\/solutions\/[^/]+\/layout\/?$/, /^\/master\/backgrounds\/[^/]+\/editor\/?$/];

/** Whether `pathname` is a full-screen editor. */
export function isFullScreenPath(pathname: string): boolean {
  return FULL_SCREEN_PATHS.some((pattern) => pattern.test(pathname));
}
