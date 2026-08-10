import { Box, Button, IconButton, Paper, Stack, Typography } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import {
  BatteryStd as BatteryIcon,
  Close as CloseIcon,
  Map as ZoneIcon,
  MyLocation as SeedIcon,
  Wifi as WifiIcon,
  WifiOff as WifiOffIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import type { Robot } from './fleetTypes';
import { STATUS_TONE, modeIsTrustworthy, modeMark } from './robotStatus';

export interface RobotPopupProps {
  robot: Robot;
  /** 로봇이 서 있는 존 이름 — 오버레이에서 찾은 값. 없으면 `—`. */
  zoneLabel: string | null;
  /**
   * 표시할 위치가 있는가 (이월 A4-a). `false` = 측위 전이고 시드도 없다.
   *
   * 이때 팝업은 마커가 아니라 현장 중앙에 선다. 그 사실을 글로 말하지 않으면
   * 운영자는 로봇이 정말 거기 있다고 읽는다 — 존 칸이 비어 있는 것만으로는
   * "존 밖"과 "위치 자체를 모름"이 구분되지 않는다.
   */
  poseKnown?: boolean;
  onClose: () => void;
  /**
   * 초기 위치 지정 시작 (#113 A4-b). 미지정이면 버튼을 숨긴다(RBAC 는 호출자 판정).
   *
   * 이 액션이 팝업에 있는 이유: 초기 위치를 정하려면 **어느 로봇인지 먼저
   * 정해야** 하고, 지도에서 로봇을 고른 상태가 정확히 그 상태다. 예전처럼
   * 화면 아래 폼에서 로봇 ID 를 손으로 치게 하면 지도를 두고도 좌표를
   * 타이핑하게 된다.
   */
  onStartSeeding?: () => void;
  /** 저장된 시드가 있으면 해제도 같은 자리에서. */
  onClearSeed?: () => void;
  hasSeed?: boolean;
  seedBusy?: boolean;
}

/**
 * 맵 위 로봇 정보 팝업 (ui_spec §3.2.1 "로봇 클릭 → 정보 팝업", 시안 `robotPopup`).
 *
 * 로스터에도 같은 값이 있지만 여기 있어야 하는 이유는 **위치와 함께** 읽히기
 * 때문이다 — "저 구석에서 멈춰 선 저 로봇"이 몇 %인지 보려고 오른쪽 목록에서
 * 같은 이름을 다시 찾게 만들지 않는다.
 */
export default function RobotPopup({
  robot,
  zoneLabel,
  poseKnown = true,
  onClose,
  onStartSeeding,
  onClearSeed,
  hasSeed = false,
  seedBusy = false,
}: RobotPopupProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const tone = robot.status ? STATUS_TONE[robot.status] : 'disabled';
  const battery = robot.battery === null ? null : Math.round(robot.battery * 100);
  const batteryColor =
    battery === null || battery >= 40
      ? theme.palette.success.main
      : battery >= 20
        ? theme.palette.warning.main
        : theme.palette.error.main;
  // "연결"은 별도 신호가 아니라 로스터 판정의 파생이다 — 보고가 끊긴 로봇이
  // Offline 이므로(§3.2.2), 그 하나만 끊김으로 읽는다.
  const offline = robot.status === 'Offline';
  // 목록에서 본 「수동」이 팝업에서 사라지면 안 된다 — 마커가 아니라 **선택된
  // 로봇의 상세**라 같은 사실을 들어야 한다(시안 A4). 자리는 상태 칩 왼쪽.
  const mark = modeIsTrustworthy(robot.runState) ? modeMark(robot.mode) : null;
  const markColor = mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);

  return (
    <Paper
      elevation={8}
      sx={{ width: 214, borderRadius: 2, overflow: 'hidden', border: 1, borderColor: 'divider' }}
    >
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        spacing={1}
        sx={{ px: 1.5, py: 1.25, bgcolor: 'grey.900', color: 'common.white' }}
      >
        <Typography noWrap sx={{ fontSize: 13, fontWeight: 700 }}>
          {robot.serialNumber ?? robot.robotId.slice(0, 8)}
        </Typography>
        <Stack direction="row" alignItems="center" spacing={1}>
          {mark && (
            <Box
              component="span"
              sx={{
                px: 0.625,
                height: 18,
                lineHeight: '18px',
                borderRadius: 0.75,
                fontSize: 10.5,
                fontWeight: 700,
                whiteSpace: 'nowrap',
                ...(markColor
                  ? { bgcolor: markColor, color: '#fff' }
                  : { border: '1px dashed', borderColor: 'grey.500', color: 'grey.300' }),
              }}
            >
              {t(mark.labelKey)}
            </Box>
          )}
          <Box
            sx={{
              px: 0.9,
              height: 20,
              display: 'flex',
              alignItems: 'center',
              borderRadius: 5,
              fontSize: 11,
              fontWeight: 600,
              bgcolor: alpha(
                tone === 'disabled' ? theme.palette.grey[500] : theme.palette[tone].main,
                0.85,
              ),
            }}
          >
            {robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
          </Box>
          <IconButton
            size="small"
            onClick={onClose}
            aria-label={t('popup.close')}
            sx={{ color: 'inherit', p: 0.25 }}
          >
            <CloseIcon sx={{ fontSize: 15 }} />
          </IconButton>
        </Stack>
      </Stack>
      <Stack spacing={1.1} sx={{ p: 1.5 }}>
        <Stack direction="row" alignItems="center" spacing={1}>
          <BatteryIcon sx={{ fontSize: 15, color: 'text.disabled' }} />
          <Typography sx={{ fontSize: 12, color: 'text.secondary', width: 36, flex: 'none' }}>
            {t('popup.battery')}
          </Typography>
          <Box
            sx={{
              flex: 1,
              height: 6,
              borderRadius: 3,
              bgcolor: 'action.disabledBackground',
              overflow: 'hidden',
            }}
          >
            {battery !== null && (
              <Box sx={{ width: `${battery}%`, height: '100%', bgcolor: batteryColor }} />
            )}
          </Box>
          <Typography
            sx={{ fontSize: 12, fontWeight: 600, flex: 'none', fontVariantNumeric: 'tabular-nums' }}
          >
            {battery === null ? '—' : `${battery}%`}
          </Typography>
        </Stack>
        <Stack direction="row" alignItems="center" spacing={1}>
          <ZoneIcon sx={{ fontSize: 15, color: 'text.disabled' }} />
          <Typography sx={{ fontSize: 12, color: 'text.secondary', width: 36, flex: 'none' }}>
            {poseKnown ? t('popup.zone') : t('popup.pose')}
          </Typography>
          <Typography
            noWrap
            data-pose-unknown={poseKnown ? undefined : ''}
            sx={{
              fontSize: 12,
              fontWeight: 600,
              ml: 'auto',
              color: poseKnown ? undefined : 'warning.main',
            }}
          >
            {poseKnown ? (zoneLabel ?? '—') : t('popup.poseUnknown')}
          </Typography>
        </Stack>
        <Stack direction="row" alignItems="center" spacing={1}>
          {offline ? (
            <WifiOffIcon sx={{ fontSize: 15, color: 'error.main' }} />
          ) : (
            <WifiIcon sx={{ fontSize: 15, color: 'success.main' }} />
          )}
          <Typography sx={{ fontSize: 12, color: 'text.secondary', width: 36, flex: 'none' }}>
            {t('popup.link')}
          </Typography>
          <Typography sx={{ fontSize: 12, fontWeight: 600, ml: 'auto' }}>
            {offline ? t('popup.linkLost') : t('popup.linkUp')}
          </Typography>
        </Stack>
        {/* 비상정지가 걸렸을 때만 — 규격이 해제 주체까지 주므로(VDA5050 §7.8
            `activeEmergencyStop`) 운영자의 **다음 행동**을 가를 수 있다. 현장에서
            풀어야 하는 것과 원격에서 푸는 것은 다른 일이다. 걸리지 않았을 때는
            줄 자체를 세우지 않는다 — 없는 걱정을 상시로 띄우지 않는다. */}
        {robot.estopRelease && (
          <Stack direction="row" alignItems="center" spacing={1}>
            <WifiOffIcon sx={{ fontSize: 15, color: 'error.main', visibility: 'hidden' }} />
            <Typography sx={{ fontSize: 12, color: 'error.main', width: 36, flex: 'none' }}>
              {t('popup.estop')}
            </Typography>
            <Typography noWrap sx={{ fontSize: 12, fontWeight: 700, ml: 'auto', color: 'error.main' }}>
              {robot.estopRelease === 'Remote' ? t('estop.Remote') : t('estop.Manual')}
            </Typography>
          </Stack>
        )}
        {onStartSeeding && (
          <Stack direction="row" spacing={0.5} sx={{ pt: 0.25 }}>
            <Button
              size="small"
              variant="outlined"
              fullWidth
              disabled={seedBusy}
              startIcon={<SeedIcon sx={{ fontSize: 15 }} />}
              onClick={onStartSeeding}
              sx={{ fontSize: 12 }}
            >
              {t(hasSeed ? 'seed.reassign' : 'seed.assign')}
            </Button>
            {hasSeed && onClearSeed && (
              <Button
                size="small"
                color="inherit"
                disabled={seedBusy}
                onClick={onClearSeed}
                sx={{ fontSize: 12, flex: 'none' }}
              >
                {t('seed.clear')}
              </Button>
            )}
          </Stack>
        )}
      </Stack>
    </Paper>
  );
}
