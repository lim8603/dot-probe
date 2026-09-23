import { Box, Button, IconButton, Paper, Stack, Tooltip, Typography } from '@mui/material';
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

import type { AlarmLive, Robot } from './fleetTypes';
import OverrideSwitch from './OverrideSwitch';
import { STATUS_TONE, alarmGradeMark, modeIsTrustworthy, modeMark } from './robotStatus';
import type { SolutionOverride } from './useSolutionOverrides';
import { fs } from '../../theme/tokens';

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
  /** 이 로봇에 서 있는 최고 등급 활성 알람 — 있으면 사유 한 줄을 세운다. */
  alarm?: AlarmLive | null;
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
  /**
   * 이 로봇의 운영 오버라이드 (ADR-068 결정 3) — 없으면 가용이다. 로봇은 설계층이
   * 없는 유일한 종류라 「오버라이드 아니면 없음」이고, 없음이 곧 사용 중이다.
   *
   * 셋이 함께 없으면 「사용」 줄을 세우지 않는다 — 시드 지정처럼 호출자가 넘기지
   * 않은 기능은 자리도 만들지 않는다.
   */
  override?: SolutionOverride;
  canOverride?: boolean;
  /** 못 쓰는 사유 — 권한이 아니라 「끌 이름이 없다」일 수 있다(규칙 18). */
  overrideBlockedReason?: string;
  overrideBusy?: boolean;
  onToggleOverride?: (enabled: boolean) => void;
  onSetOverrideReason?: (reason: string) => void;
  onRevertOverride?: () => void;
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
  alarm = null,
  onClose,
  onStartSeeding,
  onClearSeed,
  hasSeed = false,
  seedBusy = false,
  override,
  canOverride = false,
  overrideBlockedReason,
  overrideBusy = false,
  onToggleOverride,
  onSetOverrideReason,
  onRevertOverride,
}: RobotPopupProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const tone = robot.status ? (STATUS_TONE[robot.status] ?? 'disabled') : 'disabled';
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
  /**
   * 현장이 이 로봇을 사용 중으로 두었는가 (ADR-068). `undefined` = 이 필드가 생기기
   * 전 되감기 세그먼트이므로 사용 중으로 읽는다.
   *
   * **상태와 다른 축이다.** 작업 중에 끈 로봇은 들고 있는 것을 계속 나르므로
   * `Working` 이면서 비가용일 수 있고, 그래서 칩이 상태 칩을 대신하지 않고 **나란히**
   * 선다(시안 회신 ⑤ — 정비는 로봇이 보고하는 것, 사용은 사람이 정한 것).
   */
  const inService = robot.enabled !== false;
  const overrideWired = Boolean(onToggleOverride && onSetOverrideReason && onRevertOverride);
  const alarmMark = alarm ? alarmGradeMark(alarm.grade) : null;
  const alarmColor = alarmMark ? theme.palette[alarmMark.tone].main : theme.palette.text.secondary;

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
        <Typography noWrap sx={{ fontSize: fs.body, fontWeight: 700 }}>
          {robot.serialNumber ?? robot.robotId.slice(0, 8)}
        </Typography>
        <Stack direction="row" alignItems="center" spacing={1}>
          {!inService && (
            <Box
              component="span"
              data-robot-unavailable
              sx={{
                px: 0.625,
                height: 18,
                lineHeight: '18px',
                borderRadius: 0.75,
                fontSize: fs.badge,
                fontWeight: 700,
                whiteSpace: 'nowrap',
                border: '1px dashed',
                borderColor: 'grey.500',
                color: 'grey.300',
              }}
            >
              {t('override.unavailable')}
            </Box>
          )}
          {mark && (
            <Box
              component="span"
              sx={{
                px: 0.625,
                height: 18,
                lineHeight: '18px',
                borderRadius: 0.75,
                fontSize: fs.badge,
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
              fontSize: fs.tag,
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
            onClick={onClose}
            aria-label={t('popup.close')}
            sx={{ color: 'inherit', p: 0.25 }}
          >
            <CloseIcon sx={{ fontSize: 15 }} />
          </IconButton>
        </Stack>
      </Stack>
      <Stack spacing={1.1} sx={{ p: 1.5 }}>
        {/* 왜 멈췄는가 — 서 있는 알람 중 가장 급한 하나(등급 글자 + 사유). */}
        {alarm && (
          <Stack direction="row" alignItems="center" spacing={0.75} data-robot-alarm sx={{ minWidth: 0 }}>
            <Box
              component="span"
              sx={{
                flex: 'none',
                px: 0.625,
                height: 18,
                lineHeight: '16px',
                borderRadius: 0.75,
                fontSize: fs.badge,
                fontWeight: 700,
                color: alarmColor,
                border: `1px solid ${alarmColor}`,
              }}
            >
              {alarmMark ? t(alarmMark.labelKey) : alarm.grade}
            </Box>
            <Tooltip title={alarm.message}>
              <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, minWidth: 0 }}>
                {alarm.message}
              </Typography>
            </Tooltip>
          </Stack>
        )}
        <Stack direction="row" alignItems="center" spacing={1}>
          <BatteryIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', width: 36, flex: 'none' }}>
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
            sx={{ fontSize: fs.caption, fontWeight: 600, flex: 'none', fontVariantNumeric: 'tabular-nums' }}
          >
            {battery === null ? '—' : `${battery}%`}
          </Typography>
        </Stack>
        <Stack direction="row" alignItems="center" spacing={1}>
          <ZoneIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', width: 36, flex: 'none' }}>
            {poseKnown ? t('popup.zone') : t('popup.pose')}
          </Typography>
          <Typography
            noWrap
            data-pose-unknown={poseKnown ? undefined : ''}
            sx={{
              fontSize: fs.caption,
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
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', width: 36, flex: 'none' }}>
            {t('popup.link')}
          </Typography>
          <Typography sx={{ fontSize: fs.caption, fontWeight: 600, ml: 'auto' }}>
            {offline ? t('popup.linkLost') : t('popup.linkUp')}
          </Typography>
        </Stack>
        {/* 「사용」 — 연결 아래 (시안 회신 ⑤). 상태 칩과 **다른 축**이라 같은 줄에
            섞지 않는다: 로봇이 보고하는 것(정비 · 이상)과 사람이 정한 것(사용)은
            갈라 두어야 운영자가 누가 이 상태를 만들었는지 안다. */}
        {overrideWired && (
          <Stack spacing={0.5} sx={{ pt: 0.25, borderTop: 1, borderColor: 'divider' }}>
            <OverrideSwitch
              enabled={inService}
              // 로봇은 설계층이 없다 (ADR-068 결정 3) — 없음이 곧 사용 중이므로
              // 되돌아갈 설계값은 늘 「사용 중」이다.
              design
              override={override}
              canWrite={canOverride}
              blockedReason={overrideBlockedReason}
              busy={overrideBusy}
              onToggle={(next) => onToggleOverride?.(next)}
              onSetReason={(reason) => onSetOverrideReason?.(reason)}
              onRevert={() => onRevertOverride?.()}
            />
            {/* 꺼도 지금 나르는 것은 계속 나른다 — 그 사실을 글로 말하지 않으면
                운영자는 껐으니 멈췄다고 읽는다 (B58). */}
            {!inService && (
              <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }} data-robot-off-note>
                {t('override.robotNote')}
              </Typography>
            )}
          </Stack>
        )}
        {/* 비상정지가 걸렸을 때만 — 규격이 해제 주체까지 주므로(VDA5050 §7.8
            `activeEmergencyStop`) 운영자의 **다음 행동**을 가를 수 있다. 현장에서
            풀어야 하는 것과 원격에서 푸는 것은 다른 일이다. 걸리지 않았을 때는
            줄 자체를 세우지 않는다 — 없는 걱정을 상시로 띄우지 않는다. */}
        {robot.estopRelease && (
          <Stack direction="row" alignItems="center" spacing={1}>
            <WifiOffIcon sx={{ fontSize: 15, color: 'error.main', visibility: 'hidden' }} />
            <Typography sx={{ fontSize: fs.caption, color: 'error.main', width: 36, flex: 'none' }}>
              {t('popup.estop')}
            </Typography>
            <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 700, ml: 'auto', color: 'error.main' }}>
              {robot.estopRelease === 'Remote' ? t('estop.Remote') : t('estop.Manual')}
            </Typography>
          </Stack>
        )}
        {onStartSeeding && (
          <Stack direction="row" spacing={0.5} sx={{ pt: 0.25 }}>
            <Button
              variant="outlined" color="inherit"
              fullWidth
              disabled={seedBusy}
              startIcon={<SeedIcon sx={{ fontSize: 15 }} />}
              onClick={onStartSeeding}
              sx={{ fontSize: fs.caption }}
            >
              {t(hasSeed ? 'seed.reassign' : 'seed.assign')}
            </Button>
            {hasSeed && onClearSeed && (
              <Button
                color="inherit"
                disabled={seedBusy}
                onClick={onClearSeed}
                sx={{ fontSize: fs.caption, flex: 'none' }}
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
