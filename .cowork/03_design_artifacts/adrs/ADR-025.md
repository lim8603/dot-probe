# Architecture Decision Record — ADR-025

## ADR ID
`ADR-025`

## 제목
Fleet 실시간 채널 계약화 방식 — utoipa/OpenAPI 편입 (proto/gRPC-web 소비 기각)

## 상태
Accepted

## 날짜
2026-07-19

---

## Context (맥락)

Fleet 서버의 실시간 채널(`FleetUpdate` WS 브로드캐스트)이 **어떤 계약에도 편입되어 있지 않다** (#091 리뷰 등재, TASK-153):

- `FleetUpdate`(`servers/fleet/src/serve.rs`)는 `serde::Serialize`만 파생 — utoipa 밖, openapi.json 미포함. fleet 서버에는 openapi 생성 바이너리 자체가 없다.
- 클라 `fleetTypes.ts`가 이 형태를 **수동 미러링**하고, `fleetSocket.ts`가 `JSON.parse(...) as FleetUpdate` **무검증 캐스트**로 소비한다.
- `proto/fleet.proto` 타입드 계약이 존재하지만 클라이언트가 소비하지 않는다 — 죽은 계약.

관제 상세(§13 관제 단계)가 이 채널 위에 쌓이기 전이 마지막 싼 시점이다.

## Decision Drivers (결정 요인)

- Solution 서버는 이미 **스키마 우선 계약**(#087 G1: utoipa → openapi.json → `gen:api` → `generated.ts` + 드리프트 가드 테스트) 관용구가 정착돼 있다.
- 현행 전송은 WS 텍스트 JSON — 이미 동작 중이고 관제 요구(수 Hz 로봇 포즈 스트림)에 충분하다.
- proto 소비는 gRPC-web 브리지(tonic-web)나 protobuf-js 코드젠 체인 등 **신규 인프라 계층**을 요구한다.

## Options Considered (검토한 옵션)

### Option A: utoipa/OpenAPI 편입 (채택)
`FleetUpdate`·`RobotPosition`에 `ToSchema` 파생 → fleet 서버에 openapi 생성 바이너리 신설(솔루션 서버 관용구 복제) → 클라 codegen 타입 소비 + 드리프트 가드. 전송은 현행 WS JSON 유지.

### Option B: proto/gRPC-web 소비 (기각)
`fleet.proto`를 계약 SSOT로 삼고 클라가 protobuf를 소비. → 타입 안전은 강하나 전송 계층 교체(또는 이중화)와 코드젠 인프라 신설 비용이 든다. 현행 JSON 채널이 요구를 충족하는 상태에서 이득이 비용을 정당화하지 못한다.

---

## Decision (결정)

**Fleet 실시간 채널을 utoipa/OpenAPI 계약에 편입한다.**

1. `FleetUpdate`·`RobotPosition`(및 WS로 나가는 모든 페이로드 타입)에 `utoipa::ToSchema` 파생.
2. `servers/fleet/src/bin/openapi.rs` 신설 → `servers/fleet/openapi.json` 생성. WS 채널 자체는 OpenAPI 경로로 표현되지 않으므로, 스키마 컴포넌트 등재 + 채널 문서화 주석으로 계약을 고정한다.
3. **드리프트 가드**: 솔루션 서버와 동급 — 생성물과 저장소 내 openapi.json 불일치 시 테스트 실패.
4. 클라: `gen:api` 파이프라인에 fleet 스키마 추가 → 수동 `fleetTypes.ts`를 codegen 유래 타입으로 대체, `fleetSocket.ts`는 무검증 캐스트 대신 **런타임 구조 가드**를 거쳐 dispatch.
5. `proto/fleet.proto`는 서버 내부/향후 로봇측 계약으로 존치하되, **웹 클라이언트 계약의 SSOT는 openapi.json**으로 한다.

## Consequences (영향)

- **긍정**: 관제 상세가 계약된 타입 위에서 시작한다. 서버 필드 변경이 드리프트 가드에 즉시 걸린다(수동 미러링 소멸). 솔루션·플릿 두 서버가 동일 계약 관용구를 공유한다.
- **비용**: fleet 서버에 utoipa 의존성 추가 + openapi 바이너리·가드 테스트 + 클라 gen 파이프라인 확장. 기계적 작업 위주.
- **경계**: 전송 성능이 병목이 되는 시점(로봇 수백 대 고빈도 스트림)에는 바이너리 인코딩 재평가 — 그때는 `fleet.proto`가 출발점이 된다(재평가 트리거 명시).

## 관련

- TASK-153 — 본 결정의 이행 Task (계약화 + `/fleet?robot=` 딥링크 배선)
- #087 G1 — 스키마 우선 계약 결정 (솔루션 서버 관용구의 원 결정)
- #091 Fable 5 아키텍트 리뷰 — `FleetUpdate` 계약 밖·proto 미소비·죽은 딥링크 등재
- ADR-019 — ports semver 안정 약속 (계약 규율의 상위 원칙)
