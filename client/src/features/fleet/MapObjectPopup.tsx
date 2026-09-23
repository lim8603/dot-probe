/**
 * 맵 객체 팝업 — 영역 · 노드 · 링크 · 포트 · 설비 다섯이 **한 카드**를 쓴다
 * (ADR-068 · 시안 회신 ④).
 *
 * 로봇 팝업과 같은 계열인 이유: 맵에서 무언가를 고르면 그 자리에 카드가 선다는
 * 규칙이 하나여야 하고, 다섯 종류마다 카드를 따로 두면 종류가 늘 때마다 화면이
 * 늘어난다. 다른 것은 **머리에 적히는 종류와 이름**뿐이다.
 *
 * 여기 있는 것은 「사용」 하나다. 라이브 레이아웃을 관제에서 고치는 길은 없다
 * (ADR-020 — 라이브는 불변이고, 고치려면 복사해서 승격한다).
 */
import { Box, IconButton, Paper, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { Close as CloseIcon } from '../../components/icons';
import OverrideSwitch from './OverrideSwitch';
import type { OverrideKind, SolutionOverride } from './useSolutionOverrides';
import { fs } from '../../theme/tokens';

/** 팝업이 다루는 다섯 — 로봇은 제 팝업이 따로 있다. */
export type MapObjectKind = Exclude<OverrideKind, 'robot'>;

export interface MapObjectPopupProps {
  kind: MapObjectKind;
  objectId: string;
  /** 사람이 부르는 이름. 없는 객체(이름 없는 노드 등)는 id 로 대신한다. */
  name: string | null;
  /** 종류마다 한 줄 — 영역의 분류, 링크의 방향처럼 그 객체를 가르는 사실. */
  detail?: string | null;
  enabled: boolean;
  design: boolean;
  override?: SolutionOverride;
  canWrite: boolean;
  busy?: boolean;
  onClose: () => void;
  onToggle: (enabled: boolean) => void;
  onSetReason: (reason: string) => void;
  onRevert: () => void;
}

export default function MapObjectPopup({
  kind,
  objectId,
  name,
  detail,
  enabled,
  design,
  override,
  canWrite,
  busy = false,
  onClose,
  onToggle,
  onSetReason,
  onRevert,
}: MapObjectPopupProps) {
  const { t } = useTranslation('fleet');

  return (
    <Paper
      elevation={8}
      data-object-popup={kind}
      sx={{ width: 240, borderRadius: 2, overflow: 'hidden', border: 1, borderColor: 'divider' }}
    >
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        spacing={1}
        sx={{ px: 1.5, py: 1.25, bgcolor: 'grey.900', color: 'common.white' }}
      >
        <Stack sx={{ minWidth: 0 }}>
          {/* 종류가 먼저 — 같은 id 가 영역일 수도 노드일 수도 있고, 무엇을 끄는지
              모르고 끄는 것이 이 화면에서 가장 비싼 실수다. */}
          <Typography sx={{ fontSize: fs.badge, opacity: 0.8, lineHeight: 1.2 }}>
            {t(`override.kind.${kind}`)}
          </Typography>
          <Typography noWrap sx={{ fontSize: fs.body, fontWeight: 700 }}>
            {name ?? objectId}
          </Typography>
        </Stack>
        <Stack direction="row" alignItems="center" spacing={0.5}>
          {/* 꺼진 것은 머리에서도 말한다 — 카드를 끝까지 읽지 않아도 보이게. */}
          {!enabled && (
            <Box
              data-object-off
              sx={{
                px: 0.9,
                height: 20,
                display: 'flex',
                alignItems: 'center',
                borderRadius: 5,
                fontSize: fs.tag,
                fontWeight: 600,
                border: '1px dashed',
                borderColor: 'grey.500',
                color: 'grey.300',
              }}
            >
              {t('map.disabledTag')}
            </Box>
          )}
          <IconButton
            onClick={onClose}
            aria-label={t('popup.close')}
            sx={{ color: 'inherit', p: 0.25 }}
          >
            <CloseIcon sx={{ fontSize: 15 }} />
          </IconButton>
        </Stack>
      </Stack>

      <Stack spacing={1} sx={{ p: 1.5 }}>
        {detail && (
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{detail}</Typography>
        )}
        <OverrideSwitch
          enabled={enabled}
          design={design}
          override={override}
          canWrite={canWrite}
          busy={busy}
          onToggle={onToggle}
          onSetReason={onSetReason}
          onRevert={onRevert}
        />
      </Stack>
    </Paper>
  );
}
