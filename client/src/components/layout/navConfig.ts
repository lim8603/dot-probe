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
import type { Permission } from '../../features/auth/rbac';

/**
 * SideNav section tree: operations, solutions, simulation, master data and system. Section
 * headers are non-clickable labels; every item sits at the same depth. Master data routes live
 * under `/master/*`.
 *
 * Simulation is its own **access mode**: it feeds fake input into the world. Operations deal with
 * what happens; simulation makes things happen. The split is a safety boundary: fault injection on
 * an operations screen would get clicked on a real site.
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
  key: 'operations' | 'solutions' | 'simulation' | 'master' | 'system';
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
    key: 'solutions',
    items: [
      {
        key: 'solutions',
        path: '/solutions',
        permission: 'solution:read',
        Icon: FormatListBulleted,
      },
      {
        key: 'compare',
        path: '/solutions/compare',
        permission: 'solution:read',
        Icon: Compare,
        unreleased: true,
      },
      // No promote entry: promotion happens at the gate in solution detail, and a promotion request
      // queue has nothing to hold without an approval workflow. See ADR-065. No deploy entry either:
      // the software screen, the order dialog's update tab and solution detail already deploy.
    ],
  },
  {
    // A role without permission has every item filtered out and the section disappears; this shell
    // leaves no disabled placeholders.
    key: 'simulation',
    items: [
      {
        key: 'orderSim',
        path: '/simulation/orders',
        permission: 'simulation:read',
        Icon: Bolt,
      },
      {
        // The map draws a robot as a filled arrowhead, so the menu uses the same shape. It differs from
        // the master data `robots` (`SmartToy`) silhouette on purpose: a collapsed nav hides the section
        // headers and leaves only tooltips, so identical glyphs could not be told apart.
        key: 'robotSim',
        path: '/simulation/robots',
        permission: 'simulation:read',
        Icon: Navigation,
        unreleased: true,
      },
      {
        key: 'environment',
        path: '/simulation/environment',
        permission: 'simulation:read',
        Icon: Public,
        unreleased: true,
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
      // The editor's equipment placement tool uses `Memory`: the same word, but this is the **register**
      // (what was registered) and that is **one action placing it on the map**. The design split them on
      // purpose; do not unify.
      { key: 'equipments', path: '/master/equipments', permission: 'solution:read', Icon: Build },
      // Protocols follow equipment. See ADR-063.
      { key: 'protocols', path: '/master/protocols', permission: 'solution:read', Icon: Protocol },
      { key: 'payloads', path: '/master/payloads', permission: 'solution:read', Icon: Inventory2 },
      { key: 'payloadTags', path: '/master/payload-tags', permission: 'solution:read', Icon: Label },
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
    // System: Solution server global settings. Anyone may open it; the page gates changes with
    // `settings:write` (read-only below administrator).
    key: 'system',
    items: [
      { key: 'settings', path: '/settings', Icon: Settings },
      // A pair is chosen by several solutions, not owned by one, so it is not reached from a
      // solution's detail. See ADR-082.
      { key: 'fleetPairs', path: '/fleet-pairs', permission: 'solution:read', Icon: Dns },
    ],
  },
];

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
