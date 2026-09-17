import type { ElementType, ReactNode } from 'react';
import { IconButton, Tooltip, type IconButtonProps } from '@mui/material';

export interface RowIconButtonProps extends Omit<IconButtonProps, 'size' | 'title' | 'color'> {
  /** 이름 — 툴팁과 접근성 이름이 같은 글자를 든다(규칙 19 · icon-map §15 「뜻은 툴팁 글자가 든다」). */
  title: string;
  /** 툴팁에 다른 문장(막힌 사유 등)을 띄울 때. 접근성 이름은 `title` 그대로다. */
  tooltip?: ReactNode;
  /** 색 = 뜻(기준정보 색 규칙): 기본 회색 · `error` = 되돌릴 수 없는 것 · `primary` = 강조. */
  color?: 'default' | 'primary' | 'error';
  component?: ElementType;
  to?: string;
}

/**
 * 격자 · 목록 **행 안**의 액션 버튼 한 벌 — 28×28 · 테두리 1px · radius 4 · 툴팁이 이름
 * (design-context 🧭 기준정보 UX 통일 「액션 버튼 규칙」 · icon-map §15 「행 액션 공통」).
 *
 * 머리의 액션은 글자 버튼(외곽선)이고 행 안은 이 조각뿐이다 — 자리마다 크기가 달라지면
 * 같은 줄에 선 아이콘이 흔들린다(§15 가 되돌린 이유). 비활성 버튼은 이벤트가 없어
 * 툴팁이 `span` 을 감싼다.
 */
export default function RowIconButton({
  title,
  tooltip,
  color = 'default',
  disabled,
  sx,
  children,
  ...rest
}: RowIconButtonProps) {
  const button = (
    <IconButton
      size="small"
      aria-label={title}
      disabled={disabled}
      sx={{
        width: 28,
        height: 28,
        p: 0,
        border: '1px solid',
        borderColor: 'divider',
        borderRadius: 1,
        color: color === 'default' ? 'text.secondary' : `${color}.main`,
        '&.Mui-disabled': { borderColor: 'action.disabledBackground' },
        '& .MuiSvgIcon-root': { fontSize: 18 },
        ...sx,
      }}
      {...rest}
    >
      {children}
    </IconButton>
  );
  return (
    <Tooltip title={tooltip ?? title}>
      {disabled ? <span style={{ display: 'inline-flex' }}>{button}</span> : button}
    </Tooltip>
  );
}
