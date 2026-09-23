import { useState } from 'react';
import { Check } from '@mui/icons-material';
import { Alert, Box, Chip, List, ListItemButton, ListItemText, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from '../CrudForm/FormDialogFrame';
import { fs } from '../../theme/tokens';

export interface SwapOption {
  id: string;
  name: string;
  /** 이름 아래 한 줄 — 제원 요약(구동 방식 · 적재 자리 / 치수 · 중량 · 적재 방식). */
  meta?: string;
  /** 범용(시스템 제공) 행 — 칩으로 표시. */
  generic?: boolean;
}

/**
 * 개체의 타입을 바꾸는 다이얼로그(ADR-069 · 시안 `RobotMasterDetail` · `PayloadMasterDetail`
 * 「모델 교체」 · 「타입 교체」 — 설비 「타입 교체」와 같은 꼴). 후보 목록에서 하나를 고르면
 * 주 버튼이 「교체」로 바뀐다. 무엇이 후보인지(같은 종류 · 실물만)는 호출자가 거른다 —
 * 서버가 같은 규칙으로 다시 거부하므로 여기서는 고르기만 한다.
 */
export default function TypeSwapDialog({
  open,
  title,
  subtitle,
  note,
  emptyText,
  pickLabel,
  applyLabel,
  options,
  busy = false,
  onClose,
  onApply,
}: {
  open: boolean;
  title: string;
  subtitle: string;
  /** 바뀌지 않는 것 · 호환돼야 하는 것을 한 줄로. */
  note: string;
  emptyText: string;
  /** 고른 것이 없을 때의 주 버튼 라벨. */
  pickLabel: string;
  applyLabel: string;
  options: SwapOption[];
  busy?: boolean;
  onClose: () => void;
  onApply: (id: string) => void;
}) {
  const { t: tc } = useTranslation('common');
  // 고른 것은 닫히거나 적용될 때 지운다 — 다음에 열 때 지난 선택이 남지 않게.
  const [picked, setPicked] = useState<string | null>(null);
  const close = () => {
    setPicked(null);
    onClose();
  };

  return (
    <FormDialogFrame
      narrow
      open={open}
      title={title}
      onSubmit={(e) => {
        e.preventDefault();
        if (!picked) return;
        onApply(picked);
        setPicked(null);
      }}
      onClose={close}
      busy={busy}
      submitLabel={picked ? applyLabel : pickLabel}
      submitDisabled={!picked}
      cancelLabel={tc('action.cancel')}
    >
      <Typography variant="body2" color="text.secondary">
        {subtitle}
      </Typography>
      {options.length === 0 ? (
        <Alert severity="info" variant="outlined">
          {emptyText}
        </Alert>
      ) : (
        <List disablePadding sx={{ border: 1, borderColor: 'divider', borderRadius: 1 }}>
          {options.map((option) => {
            const on = option.id === picked;
            return (
              <ListItemButton
                key={option.id}
                selected={on}
                onClick={() => setPicked(option.id)}
                role="radio"
                aria-checked={on}
                sx={{ py: 0.75 }}
              >
                <ListItemText
                  primary={
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                      <Typography variant="body2" sx={{ fontWeight: on ? 700 : 500 }}>
                        {option.name}
                      </Typography>
                      {option.generic && (
                        <Chip variant="outlined" label={tc('typeSwap.generic')} sx={{ height: 20, fontSize: fs.tag }} />
                      )}
                    </Box>
                  }
                  secondary={option.meta}
                  slotProps={{ secondary: { variant: 'caption', noWrap: true } }}
                />
                {on && <Check fontSize="small" color="primary" />}
              </ListItemButton>
            );
          })}
        </List>
      )}
      <Alert severity="warning" variant="outlined" icon={false}>
        {note}
      </Alert>
    </FormDialogFrame>
  );
}
