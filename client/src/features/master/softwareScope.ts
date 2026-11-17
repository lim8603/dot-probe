/**
 * Software screen tabs and the scope that survives tab switches.
 *
 * Kept out of the component file for react-refresh/only-export-components.
 */

/**
 * The three layers in tab order (package, release, installed instance), the hosts that answered
 * discovery and can become installs, then the updates the fleet handed over.
 */
export const SW_TABS = ['packages', 'releases', 'instances', 'discovery', 'updates'] as const;
export type SwTab = (typeof SW_TABS)[number];

/**
 * Scope that follows the user across tabs. Drill-downs set it and the chip row shows it, so a
 * short list never looks unexplained.
 */
export interface SwScope {
  /** Narrowed to one package. */
  packageId?: string;
  packageName?: string;
  /** Narrowed to one release; meaningful on the instances tab only. */
  releaseId?: string;
  releaseLabel?: string;
}

/** Input shared by the three panels: read the scope, write it back through a drill-down. */
export interface SwPanelProps {
  scope: SwScope;
  onDrill: (tab: SwTab, patch: SwScope) => void;
}
