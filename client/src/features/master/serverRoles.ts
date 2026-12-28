/** Server role values (`ROLES` in the server's auth module), highest first. */
export const SERVER_ROLES = ['Developer', 'Administrator', 'Manager', 'Operator'] as const;

export type ServerRole = (typeof SERVER_ROLES)[number];

/** Lowest first, the order of the permission table's columns and of the role options. */
export const SERVER_ROLES_ASCENDING: readonly ServerRole[] = [...SERVER_ROLES].reverse();
