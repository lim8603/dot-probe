/**
 * 버전 탭의 **한 행** — 넷(배경 · 규약 · 작업지시서 · 작업양식)이 같은 표를 쓰기 위한
 * 정규화 (ADR-065 Amendment 1: 버전 · 발행 시각 · 발행자 · 출처 · 참조 n — 사람이 적는
 * 설명 칸은 없다).
 *
 * 서버 행 셋(`ProtocolVersion` · `WorkInstructionVersion` · `JobTemplateVersion`)은
 * 같은 다섯 칸을 들고 있어 [[toVersionRow]] 하나로 닿는다. 배경(`MapVersion`)은 칸 이름이
 * 다르고 출처가 잡 원천에서 나와 호출자가 직접 [[VersionRow]] 를 만든다.
 */

export type VersionOrigin =
  /** 옛 버전을 다시 발행한 것 — 출처에 「v{from} 에서 복원」이 선다. */
  | { kind: 'restored'; from: number }
  /** 파일에서 들어온 첫 판(형식은 배경만 안다). */
  | { kind: 'import'; format?: string }
  /** 배경 편집기가 발행한 것. */
  | { kind: 'editor' }
  /** 빈 배경 첫 판. */
  | { kind: 'blank' }
  /** 카드에서 고쳐 저장한 것 — 규약 · 작업지시서 · 작업양식의 기본값. */
  | { kind: 'save' };

export interface VersionRow {
  /** 표 key — 도메인 안에서 유일하면 된다(버전 번호). */
  version: number;
  publishedAt: string;
  publishedBy: string | null;
  origin: VersionOrigin;
  /** 이 버전을 핀한 비초안 솔루션 수. `null` = 아직 모른다(배경은 따로 센다). */
  references: number | null;
}

/** 「출처」 낱말 — 버전 탭과 재핀 다이얼로그가 같이 읽는다. `t` = `common` 네임스페이스. */
export function originLabel(origin: VersionOrigin, t: (key: string, options?: Record<string, unknown>) => string): string {
  switch (origin.kind) {
    case 'restored':
      return t('versions.origin.restored', { from: origin.from });
    case 'import':
      return origin.format ? t('versions.origin.importFormat', { format: origin.format }) : t('versions.origin.import');
    case 'editor':
      return t('versions.origin.editor');
    case 'blank':
      return t('versions.origin.blank');
    default:
      return t('versions.origin.save');
  }
}

/** 규약 · 작업지시서 · 작업양식 버전 행이 공통으로 드는 칸. */
export interface ServerVersionLike {
  version: number;
  created_at: string;
  created_by_name?: string | null;
  restored_from?: number | null;
  referenced_by: number;
}

/**
 * 서버 버전 행 → 표 행. 출처는 구조 필드로만 정한다: `restored_from` 이 있으면 복원,
 * 없으면 저장 — v1 이 임포트에서 왔는지는 서버가 기록하지 않아(TASK-177 S0 계약 0)
 * 여기서 추측하지 않는다.
 */
export function toVersionRow(row: ServerVersionLike): VersionRow {
  return {
    version: row.version,
    publishedAt: row.created_at,
    publishedBy: row.created_by_name ?? null,
    origin: row.restored_from != null ? { kind: 'restored', from: row.restored_from } : { kind: 'save' },
    references: row.referenced_by,
  };
}

/** 최신이 위로 — 서버 정렬을 믿지 않고 표가 스스로 세운다(「현재」 = 첫 행). */
export function sortNewestFirst<T extends { version: number }>(rows: T[]): T[] {
  return [...rows].sort((a, b) => b.version - a.version);
}

/** 참조 행이 공통으로 드는 칸 — `ProtocolReference` · `WorkInstructionReference` · `JobTemplateReference`. */
export interface ReferenceLike {
  /** `draft` | `live` | `retired` */
  lifecycle: string;
  /** 핀한 버전 — 초안은 `null`(승격 때 머리를 핀한다). */
  version?: number | null;
}

/**
 * 저장 막대의 핀 안내 — 초안 아닌 솔루션이 **머리**를 핀한 수. 0 이 아니면 저장이
 * v{head+1} 을 낳는다(서버 규칙 · 화면은 알릴 뿐이다). 없으면 `null` = 제자리 저장.
 */
export function pinNoteFor(references: ReferenceLike[], head: number): { count: number; next: number } | null {
  const count = references.filter((r) => r.lifecycle !== 'draft' && r.version === head).length;
  return count > 0 ? { count, next: head + 1 } : null;
}
