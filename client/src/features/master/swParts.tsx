import type { ReactNode } from 'react';
import { Box, ButtonBase, Stack, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { OsLinux, OsMacos, OsWindows, type SvgIconComponent } from '../../components/icons';
import { fs } from '../../theme/tokens';

/**
 * Drill-down card: icon, one-line title and one line saying what the target shows. The three
 * tabs keep pointing at each other, so this is one shared piece.
 */
export function SwDrillCard({
  icon: Icon,
  label,
  sub,
  onClick,
}: {
  icon: SvgIconComponent;
  label: ReactNode;
  sub: ReactNode;
  onClick: () => void;
}) {
  return (
    <ButtonBase
      onClick={onClick}
      sx={{
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'flex-start',
        gap: 0.25,
        minWidth: 200,
        px: 1.75,
        py: 1.5,
        border: 1,
        borderColor: 'divider',
        borderRadius: 2,
        textAlign: 'left',
        '&:hover': { borderColor: 'primary.main', bgcolor: 'probe.bgSubtle' },
      }}
    >
      <Icon fontSize="small" color="primary" sx={{ mb: 0.5 }} />
      <Typography variant="subtitle2" component="span">
        {label}
      </Typography>
      <Typography variant="caption" component="span" color="probe.textFaint">
        {sub}
      </Typography>
    </ButtonBase>
  );
}

const OS_GLYPH: Record<string, SvgIconComponent> = { linux: OsLinux, windows: OsWindows, macos: OsMacos };

/** OS badge row: 22 px glyphs with the name in a tooltip, because text chips were too wide for the column. */
export function SwOsBadges({ osList }: { osList: string[] }) {
  const { t } = useTranslation('solution');
  return (
    <Stack direction="row" spacing={0.5} sx={{ alignItems: 'center', height: '100%' }}>
      {osList.map((os) => {
        const Glyph = OS_GLYPH[os];
        const label = t(`swPackages.os.${os}`, { defaultValue: os });
        return (
          <Tooltip key={os} title={label}>
            <Box
              role="img"
              aria-label={label}
              sx={{
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: 22,
                height: 22,
                borderRadius: 1,
                bgcolor: 'action.selected',
                color: 'text.secondary',
                fontSize: fs.micro,
                fontWeight: 700,
              }}
            >
              {Glyph ? <Glyph sx={{ fontSize: 14 }} /> : label.slice(0, 1)}
            </Box>
          </Tooltip>
        );
      })}
    </Stack>
  );
}
