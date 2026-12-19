import type { ReactNode } from 'react';
import { Navigate, useLocation } from 'react-router-dom';
import { isUnreleasedPath } from './navConfig';

/**
 * Route guard for entries kept out of this release (`unreleased` in the nav config): their address
 * sends the visitor to the main screen instead of a placeholder. The menu flag is the only switch,
 * so an entry brought back opens again without touching the routes.
 */
export default function ReleasedRoute({ children }: { children: ReactNode }) {
  const { pathname } = useLocation();
  if (isUnreleasedPath(pathname)) return <Navigate to="/" replace />;
  return <>{children}</>;
}
