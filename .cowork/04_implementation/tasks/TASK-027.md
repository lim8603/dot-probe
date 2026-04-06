# TASK-027: 안전 레벨별 속도 제한 (Emergency/Warning/Caution)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-027 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #014 |

---

## 의도

ISO 3691-4 기반의 이중 제한(factor + absolute cap)을 구현하여 안전 등급별 속도 제한을 적용한다.

## 구현 내용

- `SafetySpeedLimit` 구현 — factor 제한 + absolute cap 이중 적용 (safety.rs)
- `AlarmGrade` 4단계 확장 (types.rs)
- 안전 속도 제한을 runtime 파이프라인에 교체 적용 (runtime.rs)

## 주요 결정

- 이중 제한(factor + absolute cap) 채택 — 설정 오류 방어
- ISO 3691-4 §5.3.4 준수
- ADR-005 작성

## 산출물

- `core/probe-robot/src/safety.rs` (수정)
- `core/probe-robot/src/types.rs` (수정)
- `core/probe-robot/src/runtime.rs` (수정)
- `.cowork/03_design_artifacts/adrs/ADR-005_*.md`

## 테스트

- 11개 단위 테스트
