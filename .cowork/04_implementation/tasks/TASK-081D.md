# TASK-081D: probe-device 크레이트 해체 (Cancelled)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081D |
| 관련 Milestone | MS-010 (Device & Attachment Framework) |
| 상위 TASK | TASK-081 (umbrella) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Cancelled (2026-04-25 #055)** |
| Cancel 사유 | ADR-013 Amendment 2026-04-25: device 슬롯은 `probe-device` 단일 크레이트 내 모듈로 **영구 유지**. 분리 실익 없음 (trait 전용 경량 크레이트, monorepo, heavy dep 유입 경로 없음). core/ 디렉토리 오염 (16→29) + 13 Cargo.toml 유지 비용 대비 이득 없음. YAGNI 적용 |
| 참조 세션 | #055 (Cancel 결정), #058~#059 (TASK-127B 정리 — Phase 박스 제거 + 본문 stale 절 삭제) |

---

## 본 TASK 의 본질 (역사적 맥락)

TASK-081 umbrella 분할 시점 (2026-04-24 #051) 에 본 TASK 는 "MS-010 Phase 3 TASK-086 DeviceFactory 착수 직전 일괄 해체" 로 등록되었다.

세션 #055 에서 ADR-013 Amendment 2026-04-25 로 **분리 결정 자체가 영구 철회** 되었다. 이로써 본 TASK 는 Cancelled.

상세 사유와 영구 유지 결정의 본문은 **ADR-013** (Amendment trail 정리는 TASK-127C 의 일부로 hard reset 예정).

---

## 호출처 영향

- 본 TASK 가 Cancelled 되어 호출처 영향 없음. 기존 `probe-device::{slot}` 모듈 구조 유지.
- DeviceFactory (TASK-086) 는 단일 `probe-device` 크레이트 내 모듈을 직접 import.
