import { Chip } from '@mui/material';
import { fs } from '../theme/tokens';

/**
 * How many rows a list, tab or section holds, beside its title.
 *
 * Neutral grey on purpose: a count is neither the main action nor the thing picked, the only two
 * meanings primary carries, so every count reads the same wherever it stands.
 */
export default function CountChip({ count }: { count: number | string }) {
  return <Chip label={count} sx={{ height: 20, fontSize: fs.badge, fontWeight: 700 }} />;
}
