/**
 * List resource segments `useCrudResource` accepts.
 *
 * With raw string paths a typo shows up only as a runtime 404 (`/work-instruction-packs` versus
 * `/work-instructions` was exactly that). Only segments with a server list contract (`ListSpec`,
 * `servers/solution/src/page.rs`) are listed; a new resource adds one line here with its server
 * route, and every later typo fails to compile.
 */
export const CRUD_RESOURCES = [
  'equipment-types',
  'equipments',
  'job-templates',
  'maps',
  'organizations',
  'payload-instances',
  'payload-tags',
  'payloads',
  'protocols',
  'robot-instances',
  'robot-models',
  'solutions',
  'sw-instances',
  'sw-packages',
  'sw-releases',
  'sw-update-signals',
  'users',
  'work-instructions',
] as const;

export type CrudResource = (typeof CRUD_RESOURCES)[number];
