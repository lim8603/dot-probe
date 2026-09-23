import { Link } from '@mui/material';
import { OpenInNew as OpenInNewIcon } from '../icons';
import { Link as RouterLink } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';

/**
 * 인스턴스 런타임 링크 — 기준정보 인스턴스(로봇/운반물 개체)에서 운영(관제)
 * 실시간 뷰로 가는 딥링크 (design_decisions §10.5 재사용 서브컴포넌트).
 *
 * **원칙(§11.2):** 컬럼 헤더는 "운영"(≠"상태"). 기준정보 화면은 존재/등록만
 * 다루고 실시간 상태(위치·배터리·측위)는 복제하지 않는다 — 여기서 운영으로
 * 링크만 건다. 실제 초기 위치 지정(시드 pose)도 관제의 초기 위치 패널에서 한다.
 */
export default function InstanceRuntimeLink({ to, label }: { to: string; label?: string }) {
  const { t } = useTranslation('solution');
  return (
    <Link
      component={RouterLink}
      to={to}
      onClick={(e) => e.stopPropagation()}
      underline="hover"
      sx={{ display: 'inline-flex', alignItems: 'center', gap: 0.5, fontSize: fs.body }}
    >
      {label ?? t('common.runtimeLink')}
      <OpenInNewIcon sx={{ fontSize: 15 }} />
    </Link>
  );
}
