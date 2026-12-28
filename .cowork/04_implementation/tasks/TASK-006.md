# TASK-006: WASM 빌드 파이프라인 (probe-world, probe-event)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-006 |
| 관련 Milestone | MS-001 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #010 |

---

## 의도

브라우저에서 IR 파싱과 충돌 검사를 수행하기 위한 WASM 빌드 파이프라인을 구축한다.
네이티브와 WASM 빌드를 feature flag로 격리하여 양쪽 모두 지원한다.

## 구현 내용

- probe-world/src/wasm.rs — WASM 바인딩 (IR 파싱, Zone 조회)
- probe-event/src/wasm.rs — WASM 바인딩 (이벤트 로그 조회)
- CI wasm-pack job 추가

## 주요 결정

- `wasm` feature flag 격리 — 네이티브 빌드에 wasm-bindgen 미포함
- uuid/js 조건부 의존 — WASM 환경에서만 js feature 활성화

## 산출물

- `core/probe-world/src/wasm.rs`
- `core/probe-event/src/wasm.rs`
- `.github/workflows/ci.yml` (wasm-pack job 추가)

## 테스트

- 0개 (컴파일 검증 — wasm-pack build 성공 확인)
