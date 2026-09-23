import type { ReactNode } from 'react';
import { Box, ButtonBase, Stack, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { OsLinux, OsMacos, OsWindows, type SvgIconComponent } from '../../components/icons';
import { fs } from '../../theme/tokens';

/**
 * 드릴다운 카드 — 아이콘 · 한 줄 제목 · 무엇이 보이는지 한 줄(시안 `drillBtn`).
 * 세 탭이 서로를 되묻는 자리라 한 조각으로 둔다.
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

/** OS 배지 줄 — 글자 칩이 열 폭을 먹어 등록 칸이 잘렸다(시안 `osBadge` 22px · 이름은 툴팁). */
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
