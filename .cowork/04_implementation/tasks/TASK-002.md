# TASK-002: proto 정의 (gRPC 서비스 5개)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-002 |
| 관련 Milestone | MS-001 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #009 |

---

## 의도

서버 간 통신을 위한 gRPC 서비스 정의와 codegen 파이프라인을 구축한다.
5개 서비스, 24개 RPC를 proto로 정의하고 tonic-build로 Rust 코드를 생성한다.

## 구현 내용

- proto/*.proto 6개 파일, 24 RPC 정의
- probe-proto/build.rs (tonic-build codegen)
- gRPC 서비스: 5개 서비스 계약 정의

## 주요 결정

- protobuf-src 거부 — Windows MSVC 비호환 문제
- system protoc + CI setup-protoc 방식 채택
- ORDER_PRIORITY_ prefix 네이밍 컨벤션

## 산출물

- `proto/*.proto` (6개 파일)
- `probe-proto/build.rs`

## 테스트

- 0개 (컴파일 검증만 — proto codegen 성공 확인)
