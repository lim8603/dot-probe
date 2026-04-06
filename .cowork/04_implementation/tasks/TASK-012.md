# TASK-012: adapters/probe-adapter-vda5050 초안

| 항목 | 내용 |
|------|------|
| Task ID | TASK-012 |
| 관련 Milestone | MS-002 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #011 |

---

## 의도

VDA5050 3.0 산업 표준 연동을 위한 도메인 타입과 양방향 매핑을 구현한다. Fleet 관리 시스템과의 표준화된 통신 기반을 마련한다.

## 구현 내용

- VDA5050 도메인 타입: Order, Node, Edge, Action 등
- 양방향 Mapper (probe-robot ↔ VDA5050)
- VDA5050 전용 에러 타입

## 주요 결정

- VDA5050 3.0을 표준 fleet 프로토콜로 채택
- Mapper 패턴으로 관심사 분리 (어댑터 내부에서 변환)

## 산출물

- `adapters/probe-adapter-vda5050/src/types.rs`
- `adapters/probe-adapter-vda5050/src/mapper.rs`
- `adapters/probe-adapter-vda5050/src/error.rs`

## 테스트

- 25개 단위 테스트
