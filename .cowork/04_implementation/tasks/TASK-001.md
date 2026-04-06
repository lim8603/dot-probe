# TASK-001: Cargo workspace + .gitattributes + CI 매트릭스 세팅

| 항목 | 내용 |
|------|------|
| Task ID | TASK-001 |
| 관련 Milestone | MS-001 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #009 |

---

## 의도

MS-001 Core Framework 크레이트를 위한 Cargo 워크스페이스 구조와 CI 파이프라인을 구축한다.
모든 후속 TASK의 빌드/테스트 인프라 기반이 된다.

## 구현 내용

- Cargo.toml 워크스페이스 루트 구성 (YAGNI — 4개 크레이트만)
- .gitattributes 설정 (LF 강제)
- rustfmt.toml (edition 2024)
- .github/workflows/ci.yml (Linux/macOS/Windows 3-OS 매트릭스)

## 주요 결정

- `crates/` 디렉토리 구조 채택 (후에 TASK-008에서 `core/`로 재구조화)
- `unsafe_code = "forbid"` — 안전성 최우선
- `clippy::all = "deny"` — 린트 무관용 정책

## 산출물

- `Cargo.toml` (workspace)
- `.gitattributes`
- `rustfmt.toml`
- `.github/workflows/ci.yml`

## 테스트

- 0개 (인프라 설정 — 빌드 검증만)
