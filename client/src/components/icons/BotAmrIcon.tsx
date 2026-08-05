import { SvgIcon, type SvgIconProps } from '@mui/material';

/**
 * 가상 로봇(`nav.robotSim`) 전용 아이콘 — 시안 `bot-amr`.
 *
 * 기준정보 「로봇」이 쓰는 MUI `SmartToy`(머리 + 안테나)와 **실루엣이 갈리도록**
 * 본체 + 바퀴로 그렸다. 이유는 접힘 상태다: 사이드바가 접히면 섹션 헤더가 사라지고
 * 라벨은 툴팁으로만 남아(`SideNav.tsx`) **아이콘이 1차 식별자**가 되는데, 둘 다
 * `SmartToy` 면 가리키기 전까지 구별되지 않는다(#137).
 *
 * 시안 원본이 stroke 계열이라 `SvgIcon` 기본값(`fill: currentColor`)을 뒤집는다 —
 * 이 리포의 나머지 내비 아이콘은 Material 채움이므로 **레일에서 혼자 가벼워 보일 수
 * 있다**. 실기동 육안 판정 후 필요하면 채움 글리프로 변환한다.
 */
export default function BotAmrIcon(props: SvgIconProps) {
  return (
    <SvgIcon
      viewBox="0 0 24 24"
      {...props}
      sx={{
        fill: 'none',
        stroke: 'currentColor',
        strokeWidth: 2,
        strokeLinecap: 'round',
        strokeLinejoin: 'round',
        ...props.sx,
      }}
    >
      <circle cx="12" cy="2.6" r="1.2" />
      <path d="M12 3.8V6" />
      <rect x="4" y="6" width="16" height="8" rx="2.5" />
      <path d="M9 9v2" />
      <path d="M15 9v2" />
      <circle cx="7.5" cy="18" r="2" />
      <circle cx="16.5" cy="18" r="2" />
      <path d="M9.5 18h5" />
    </SvgIcon>
  );
}
