# Interface Contract

> 인터페이스 명세 — 서버 간, 서버-로봇, 서버-클라이언트 통신 계약

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-001 ~ INT-007 |
| 버전 | 1.0 |
| 상태 | Draft |
| 작성일 | 2026-04-02 |

---

## 1. 개요

Probe 시스템은 다수의 서버, 로봇, 클라이언트가 서로 다른 프로토콜로 통신한다. 이 문서는 모든 통신 계약의 SSOT(Single Source of Truth)이다.

### 1.1 통신 프로토콜 맵

```
[솔루션 통합 클라이언트]
  React + TypeScript
        │
        │ REST (JSON) ─── CRUD / 명령 / 조회
        │ WebSocket (JSON) ── 실시간 스트림
        │
  ┌─────┴─────────────────────────────────────────────┐
  │     Axum HTTP + WebSocket                          │
  │                                                    │
  │  [솔루션 관리 서버] ──gRPC──→ [관제 서버]           │
  │         │                         │                │
  │         │ gRPC                    │ VDA5050 (MQTT)  │
  │         ▼                         ▼                │
  │    [SW 에이전트]           [rumqttd 브로커]          │
  │                           ┌───┴───┐               │
  │                       [로봇]    [시뮬레이션]        │
  │                                                    │
  │  [상위 시뮬레이션] ──gRPC──→ [관제 서버]            │
  └────────────────────────────────────────────────────┘
```

### 1.2 프로토콜 요약

| 구간 | 프로토콜 | 인코딩 | 스키마 소스 |
|------|---------|--------|-----------|
| 서버 ↔ 서버 | gRPC (HTTP/2, tonic) | Protobuf | `proto/*.proto` |
| 관제 ↔ 로봇/시뮬레이션 | MQTT (VDA5050 3.0) | JSON | VDA5050 공식 스키마 |
| 클라이언트 ↔ 서버 (CRUD) | REST (HTTP/1.1, Axum) | JSON | `proto/*.proto` → TS 타입 생성 |
| 클라이언트 ↔ 서버 (실시간) | WebSocket (Axum) | JSON | `proto/*.proto` → TS 타입 생성 |
| 클라이언트 ↔ WASM | 함수 호출 | Rust ↔ JS | wasm-bindgen 타입 |

### 1.3 설계 원칙

1. **`.proto`가 SSOT** — 서버 간 gRPC 계약과 클라이언트 TS 타입 모두 `.proto`에서 생성한다.
2. **프로토콜 독립 도메인** — Core/Plugin은 통신 프로토콜을 알지 못한다. Adapter가 프로토콜을 캡슐화한다 (BR-003).
3. **VDA5050 3.0 준수** — 로봇 통신은 VDA5050 토픽 이름과 메시지 포맷을 따른다. Probe 확장은 토픽 구조(중간 레벨)에만 적용한다.
4. **온프레미스 단순성** — 외부 프록시(Envoy 등) 없이 Axum 단일 서버에서 REST + WebSocket + gRPC를 서빙한다.
5. **WebSocket 인코딩 전환 가능** — 현재 JSON, 클라이언트 팬아웃 병목 측정 후 Protobuf 전환 가능하도록 설계한다.

---

## 2. 공통 정의

### 2.1 MessageEnvelope (gRPC 공통 헤더)

모든 gRPC 메시지의 최상위에 포함되는 공통 봉투. `proto/common.proto`에서 정의한다.

```protobuf
// proto/common.proto

syntax = "proto3";
package probe.common;

message MessageEnvelope {
  string message_id = 1;       // UUID — 메시지 고유 식별자
  string correlation_id = 2;   // UUID — 요청-응답 추적 (선택)
  uint64 sim_time_ms = 3;      // 시뮬레이션 시간 (밀리초, probe-clock 기준)
  string world_pack_hash = 4;  // 현재 World Pack SHA-256 해시
  string producer = 5;         // 발신 서비스 이름
  string timestamp = 6;        // ISO 8601 UTC (wall-time, 로깅 전용)
  string session_id = 7;       // 서비스 세션 번호 (ADR-084 D1)
}
```

봉투의 세 칸이 비동기 메시지의 관계를 가린다(ADR-084 · #245).

| 칸 | 가리는 것 | 규칙 |
|---|---|---|
| `session_id` | 지금 누구와 어느 회차로 일하는가 | 제공자가 `OpenSession` 으로 발행 · 그 뒤 모든 요청이 싣는다 · 제공자는 지금 세션과 **같은** 번호만 받고 나머지는 `FAILED_PRECONDITION`(`stale_session`) |
| `correlation_id` | 같은 요청이 다시 왔는가(티켓) | 실행 · 결과를 기다리며 재전송되는 요청은 기다림을 가진 쪽이 발행 때 티켓을 만들어 저장 · 재전송은 같은 티켓 · 결과도 같은 티켓을 가리킨다 · 받는 쪽은 처리한 티켓이면 새로 만들지 않고 결과를 다시 준다 |
| `message_id` | 이 전송 한 번 | 전송마다 새 UUID(로그 · 추적) · **예외 = `OrderService` 의 `CancelOrder` · `ChangeOrderPriority` · `ChangeOrderDestination`**: 답을 잃고 다시 보내는 요청은 같은 `message_id` 를 쓴다(여기서 `correlation_id` 는 주문을 가리키는 데 쓰여, 한 주문의 여러 요청을 가르지 못한다) |

상태를 통째로 미는 메시지의 순서(어느 쪽이 최신인가)는 봉투가 아니라 메시지의 `generation` 이 같은 세션 안에서 가린다. 빈 `session_id` · 빈 티켓은 한 판 동안 이전 거동으로 받는다.

### 2.2 공통 타입

```protobuf
// proto/common.proto (계속)

message Uuid {
  string value = 1;
}

message Pagination {
  int32 page = 1;       // 0-based
  int32 page_size = 2;  // 기본값: 20, 최대: 100
}

message PaginatedResponse {
  int32 total_count = 1;
  int32 page = 2;
  int32 page_size = 3;
}

message Pose {
  double x = 1;
  double y = 2;
  double theta = 3;     // rad, [-Pi ... Pi]
  optional double z = 4;
  optional string map_id = 5;
}

message Timestamp {
  string iso8601 = 1;   // YYYY-MM-DDTHH:mm:ss.fffZ
}
```

### 2.3 에러 코드 체계

```protobuf
// proto/common.proto (계속)

message ErrorDetail {
  string error_code = 1;     // 도메인.카테고리.구체 (예: SOL.LAYOUT.NOT_FOUND)
  string message = 2;        // 사람이 읽을 수 있는 설명
  map<string, string> metadata = 3;  // 추가 컨텍스트
}

// gRPC: Status Code + ErrorDetail을 trailing metadata로 전달
// REST: HTTP Status Code + JSON body로 ErrorDetail 전달
// WebSocket: 메시지 내 error 필드로 ErrorDetail 전달
```

**에러 코드 네임스페이스:**

| 접두사 | 도메인 | 예시 |
|--------|--------|------|
| `SOL` | 솔루션 관리 서버 | `SOL.USER.LOCKED`, `SOL.SOLUTION.RUNNING` |
| `FLT` | 관제 서버 | `FLT.MISSION.NOT_FOUND`, `FLT.TASK.CAPABILITY_MISMATCH` |
| `AGT` | SW 에이전트 | `AGT.UPDATE.SAFETY_CHECK_FAILED` |
| `ORD` | Order 서비스 | `ORD.ORDER.INVALID_SOURCE` |
| `COM` | 공통 | `COM.AUTH.TOKEN_EXPIRED`, `COM.PAGINATION.INVALID` |

### 2.4 인증

| 항목 | 값 |
|------|-----|
| 방식 | JWT Bearer Token |
| 전달 | REST: `Authorization: Bearer <token>` 헤더 |
| | WebSocket: 핸드셰이크의 `Sec-WebSocket-Protocol` 에 `bearer.<jwt>` 항목 (ADR-029, 구현 완료) — 브라우저는 커스텀 헤더를 못 싣고, 쿼리스트링은 액세스 로그에 남는다 |
| | gRPC: `authorization` metadata |
| 토큰 발급 | 솔루션 관리 서버 `/api/v1/auth/login` |
| 만료 | Access Token **15분**, Refresh Token 7일 — 콘솔에서 바꾼다(`auth.access_ttl_secs` · `auth.refresh_ttl_secs` · §5.2.11) |
| 역할 | Developer / Administrator / Manager / Operator |

---

## 3. gRPC 서버 간 계약

서버 프로세스 간 통신. HTTP/2 + Protobuf (tonic). 브라우저와 무관한 구간이다.

> 정본은 `proto/*.proto` 다. 아래 코드 블록은 초안 시점의 요약이라 실물과 다를 수 있다 — 필드 · RPC 는 proto 파일로 확인한다.

### 3.1 proto/ 파일 구조

```
proto/
├── common.proto          공통 타입 (MessageEnvelope, Pagination, ErrorDetail 등)
├── fleet.proto           관제 서비스
├── agent.proto           SW 에이전트 서비스
└── order.proto           Order 서비스 (MES/WMS + HostSim 공용)
```

### 3.2 ~~SolutionService~~ (퇴역 · #215 PROP-003 D5)

Fleet · agent 가 Solution 을 부르던 초안 계약이다. 실물은 방향이 바뀌어 각 RPC 가 다른 곳으로 갔다 — Solution → Fleet `InitFleet` · `SyncFleet`, agent → Solution `AgentReportingService` · `ReleaseDeliveryService`, Fleet → Solution `FleetSignalService`. 월드 전달(`GetWorldPack`)은 PROP-003 D2(번들 하나 · 운반 수단 둘)에서 다시 설계한다. 필요해지면 뜻이 분명한 이름으로 새로 만든다. `EnvironmentProfile` · `StopMode` 는 `fleet.proto` 로 옮겼다.

### 3.3 FleetService — `proto/fleet.proto`

**Provider:** 관제 서버
**Consumer:** 솔루션 관리 서버

```protobuf
syntax = "proto3";
package probe.fleet;

import "common.proto";

service FleetService {
  // 관제 기동/정지 (솔루션 관리 서버가 호출)
  rpc InitFleet(InitFleetRequest) returns (InitFleetResponse);
  rpc ShutdownFleet(ShutdownFleetRequest) returns (ShutdownFleetResponse);

  // 기준정보 정합 (ADR-039)
  rpc SyncFleet(SyncFleetRequest) returns (SyncFleetResponse);

  // Run Bundle
  rpc GetRunBundle(GetRunBundleRequest) returns (RunBundleResponse);
  rpc ListRunBundles(ListRunBundlesRequest) returns (ListRunBundlesResponse);

  // Work Instruction Pack — 관제는 지금 UNIMPLEMENTED 로 답한다(§3.3.1 「작업지시서 팩」)
  rpc FetchWorkInstructionPack(FetchPackRequest) returns (FetchPackResponse);

  // 짐 개체의 자리와 사용(ADR-115 D10) — 아래 「짐 개체의 줄」
  rpc ListPayloadMoves(ListPayloadMovesRequest) returns (ListPayloadMovesResponse);
}
```

(로봇 누적값 RPC 는 정본 `fleet.proto` 와 ADR-091 을 본다.)

**짐 개체의 줄(`ListPayloadMoves`)** — 신원이 확정된 짐의 자리가 정해질 때마다 관제가 `ledger.payload_moves` 에 한 줄을 쌓는다. 그 일이 적히는 주문 행과 같은 트랜잭션이다. Solution 이 1 분마다 읽고, 받은 줄의 `id` 를 다음 요청의 `taken` 에 적으면 관제가 지운다. 오래된 것부터 한 번에 1,000 줄이고, 더 있으면 `more` 다. 세션을 보지 않는다. 원장이 없는 관제는 `UNAVAILABLE`, `taken` 에 UUID 가 아닌 것이 있으면 `INVALID_ARGUMENT` 다.

- 다시 시작한 관제는 끝나지 않은 주문의 줄을 같은 `id` 로 다시 말한다. 받는 쪽은 `id` 하나를 한 번만 반영한다.
- 신원이 정해지지 않은 짐(찍지 않음 · 읽지 못함 · 관제가 읽지 않는 종류)은 줄이 없다.
- 아무도 가져가지 않은 줄은 끝난 주문과 같은 보존 기간(기본 90 일) 뒤에 지우고 오류 로그를 남긴다.

외부에서 일을 넣는 입구는 `OrderService`(§3.6) 하나다. 미션 제출 · 취소 · 상태 조회 RPC(`SubmitMission` · `CancelMission` · `GetFleetStatus` · `GetMissionStatus`)는 오더 원장을 건너뛰는 입구라서 걷었다(#215 PROP-003 D5). 미션은 Fleet 이 오더를 풀어낸 내부 단위이고, 관제의 미션 조작(재스케줄링)은 Fleet 내부 함수 위에 얹는다(이월 B89). 상태는 WS 팬아웃과 `GetOrderStatus` 가 보인다.

**주요 메시지:**

```protobuf
message InitFleetRequest {
  probe.common.MessageEnvelope envelope = 1;
  string solution_id = 2;
  bytes world_pack = 3;          // World Pack 바이너리
  string world_pack_hash = 4;
  string policy_json = 5;        // 솔루션 정책 문서 · 현장 옵션 전부(아래 「현장 옵션」 표 · TASK-252)
  EnvironmentProfile profile = 6;
  repeated RobotConfig robot_configs = 7;
}

message RobotConfig {
  string robot_id = 1;
  string serial_number = 2;      // MQTT 토픽용
  string manufacturer = 3;
  repeated string capabilities = 4;
  map<string, string> capability_params = 5;
  // 6 – 16 = 크기 · 이탈 한도 · 적재 · 주행(정본 = fleet.proto)
  RobotModelSettings settings = 17; // 로봇 모델이 정한 나머지 설정(§4.9) · 틀린 값은 그 묶음만 빠지고 명단은 받는다
}

// Work Instruction Pack (Fleet ↔ Solution · 초안 — 구현 없음, §3.3.1)
message FetchPackRequest {
  probe.common.MessageEnvelope envelope = 1;
  string pack_id = 2;
  string pack_hash = 3;   // SHA-256, 캐시 키
}

message FetchPackResponse {
  probe.common.MessageEnvelope envelope = 1;
  bool success = 2;
  bytes pack_data = 3;     // Pack 바이너리
  string pack_hash = 4;
}
```

#### 3.3.1 꾸러미 받기 (Fleet HTTPS → Robot · ADR-087 · TASK-202)

관제가 주인인 기준정보를 로봇이 **해시 주소로 받는 통로 하나**다. 꾸러미의 정체성 = `{kind, map, hash}`(`hash` = 꾸러미 바이트의 SHA-256 소문자 16진). 내용 주소라 무효화가 없다 — 바뀌면 새 해시다. **알림과 해시는 conduit 인계로**(§4.7), **바이트는 이 리스너로** 간다. MQTT 브로커 한도를 피하고 무선에서 이어 받기 위해서다(VDA5050 `downloadMap` 과 같은 모양). 첫 소비자는 레이아웃이고, 작업지시서 팩은 같은 받기 층의 다음 소비자다(아래 「작업지시서 팩」 · 예정).

| Method | Path | 설명 |
|--------|------|------|
| GET | `{base}/files/v1/{kind}/{sha256}` | 꾸러미 바이트. `{base}` = 관제가 알림에 싣는 주소(아래 「리스너」) |

**리스너** — `servers/fleet/src/bundle_files.rs` · 배선 = `servers/fleet/src/bin/serve.rs` `wire_bundle_files`

| 항목 | 값 |
|------|-----|
| 자리 | 콘솔 HTTP(JWT)와 **따로 연 로봇용 리스너**. `CONDUIT_FILES_LISTEN`(바인드 주소 · 예 `0.0.0.0:8443`)이 있을 때만 연다 |
| 여는 때 | 리스를 쥔 뒤 — 이중화 짝의 대기 관제는 열지 않는다. 기본 URL 은 첫 인계보다 먼저 정한다 |
| 전송 | 다른 리스너와 같은 규칙(`PROBE_TLS_CERT` · `PROBE_TLS_KEY` · 출하 빌드는 TLS 필수) + **`PROBE_TLS_CLIENT_CA` 필수** — TLS 인데 클라이언트 CA 가 없으면 기동을 거절한다. 평문은 `insecure-plaintext` 개발 빌드뿐이고 인증서 판정이 없다 |
| 로봇 확인 | 클라이언트 인증서 subject 의 **첫 Organization 이 32 자리 소문자 16 진(로봇 테넌트)** 인 것만 받는다(`probe_tls::robot_tenant_of` — 브로커와 같은 규칙). 서비스 인증서 = **403** · 인증서 없음 · 다른 CA = TLS 핸드셰이크에서 끊긴다(응답 없음) |
| `{base}` | `CONDUIT_FILES_URL` 이 있으면 그 값(리스너와 다른 스킴이면 기동 거절) · 없으면 바인드 주소 그대로 · `0.0.0.0` · `::` 바인드에 URL 이 없으면 기동 거절(로봇이 닿을 주소를 모른다) · 리스너를 열지 않은 관제는 알림의 `url` 을 빈 값으로 싣는다 |

**응답**

| 요청 | 상태 | 헤더 · 본문 |
|------|------|------------|
| 들고 있는 꾸러미 | 200 | `Content-Type: application/octet-stream` · `ETag: "<sha256>"` · `Cache-Control: public, max-age=31536000, immutable` · `Accept-Ranges: bytes` |
| `Range` 한 구간(`bytes=a-b` · 끝 열림 `a-` · 접미 `-n`) | 206 | `Content-Range: bytes a-b/<길이>` · 끝을 넘는 `b` 는 마지막 바이트로 자른다 |
| 시작이 끝을 넘는 `Range` · `-0` | 416 | `Content-Range: bytes */<길이>` · 본문 없음 |
| 여러 구간 · 다른 단위 · 못 읽는 `Range` | 200 | 전체(RFC 9110 이 무시를 허용한다) |
| 들고 있지 않은 `kind` · 해시 | **404** | 「들고 있지 않음」 — 교체로 내려간 옛 해시도 여기다 |
| 로봇을 이름 짓지 않는 인증서 | 403 | — |

**관제가 들고 있는 것(선반 · `servers/fleet/src/bundle_shelf.rs`)** — **현재 레이아웃과 예약 레이아웃 둘만**이다. 바이트는 해시마다 한 번 설치한 월드에서 다시 만든다(직렬화가 결정적이라 보관하지 않는다 · ADR-087 D2). 요청은 관제 루프를 거치지 않고 선반에서 바로 답한다. 런타임이 매 틱 인계를 보내기 전에 선반을 갱신하므로 예약 레이아웃은 그것을 알리는 인계보다 먼저 선반에 오른다. 교체가 끝나면 옛 현재는 선반에서 빠져 404 가 된다.

**`kind` 목록**

| `kind` | 내용 | 형식 | 상태 |
|--------|------|------|------|
| `layout` | 한 지도의 경로망 — 지도 id · 좌표계 · 노드 · 링크(구역 · 설비 · 포트 · 규약은 넣지 않는다) | JSON · `format = "probe.layout.v2"` · `frame = "cad"`(`probe-world::layout_bundle` · ADR-094) | **구현**(TASK-202) |
| 작업지시서 팩 | — | — | **예정** — 같은 받기 층의 다음 소비자. `kind` 이름 · 알림 자리 · 누가 언제 바꾸게 하는가는 그 꾸러미의 ADR 이 정한다(ADR-087 D1 · D9) |
| 측위 맵 | — | — | **예정**(ADR-031 · 이월 B14) |

**로봇이 받는 법(로봇 서버 · `servers/robot/src/bundle_fetch.rs` · `fleet_link/mqtt.rs`)**

1. 알림의 `url` 로 `GET`. 로봇의 상호 TLS 는 브로커에 쓰는 것과 같은 자료다(`PROBE_TLS_CA` · `PROBE_TLS_CLIENT_CERT` · `PROBE_TLS_CLIENT_KEY`). `https` URL 은 그 자료가 있어야 하고, 자료를 든 로봇은 `http` 로 받지 않는다. 서버 인증서는 URL 의 호스트 이름으로 검증한다.
2. 연결 · 핸드셰이크 · 응답 머리가 5 s 안에 오지 않거나 본문이 10 s 동안 한 바이트도 오지 않으면 그 시도를 멈춘다. 받은 바이트는 남겨 두고 다음 시도는 `Range: bytes=<받은 길이>-` 로 이어 받는다. 206 의 `Content-Range` 가 이어지지 않거나 200 이 오거나 알림의 `size` 를 넘으면 처음부터 받는다.
3. 다 받으면 **SHA-256 = 알림 `hash`** · `kind = layout` · 형식을 읽을 수 있음 · 꾸러미의 `map` = 알림 `map` 일 때만 보관한다. 아니면 버리고 다시 받는다.
4. 실패하면 1 s 쉬고 다시, 실패마다 두 배로 30 s 까지. 새 알림이 오면 바로 다시 시도한다. 관제가 그 꾸러미를 더 이상 알리지 않으면 받기를 그만둔다. 활성 관제가 바뀌면 그 관제의 알림에 실린 새 `url` 로 받는다(이중화 · ADR-081).
5. 켜기 · 보고는 §4.7.

**작업지시서 팩(예정)** — 옛 초안(세션 #006 · SRC-IC-009)은 `GET /files/v1/work-instructions/{packHash}` · 디스패치에 `download_url` · 캐시 MISS 때 관제가 Solution 에서 gRPC `FetchWorkInstructionPack` 으로 받아 LRU · TTL 캐시 · `InitFleet` 때 사전 캐시를 그렸다. **지금 구현에는 이 흐름이 없다** — 관제의 `FetchWorkInstructionPack` 은 `UNIMPLEMENTED`(「work instruction packs are distributed by the Solution server」)로 답하고(`servers/fleet/src/serve.rs`), 선반은 레이아웃만 든다. 팩이 이 층에 오를 때 정할 것 = `kind` 이름 · 바이트의 원천(관제가 만드는가 · Solution 에서 받는가)과 보관 · 퇴출 · 알림 자리(인계 범위) · 바꾸는 시점의 주인. 받기 · 검증 · 이어 받기 · 로봇 확인은 위 규칙을 그대로 쓴다.

### 3.4 ~~SimulationService~~ (퇴역 · #215 PROP-003 D5)

Solution 이 시뮬레이터를 켜고 끄던 초안 계약이다. 오더 시뮬레이터는 `OrderSimSyncService.SyncSimulation`(ADR-043 · ADR-070)이 맡는다. 주행(로봇) 시뮬레이터 기동 요청은 ADR-070 단계 C(MS-006)에서 **`SimulatorSwitchService`**(`SwitchOn` · `SwitchOff` · `GetSwitch`)로 새로 만든다.

### 3.5 AgentService — `proto/agent.proto`

**Provider:** SW 에이전트
**Consumer:** 솔루션 관리 서버

```protobuf
syntax = "proto3";
package probe.agent;

import "common.proto";

service AgentService {
  // 에이전트 등록
  rpc RegisterAgent(RegisterAgentRequest) returns (RegisterAgentResponse);

  // 헬스 보고 (에이전트 → 서버, 주기적)
  rpc ReportHealth(stream HealthReport) returns (HealthAck);

  // 업데이트 실행 (서버 → 에이전트)
  rpc ExecuteUpdate(UpdateCommand) returns (stream UpdateProgress);
}
```

**주요 메시지:**

```protobuf
message RegisterAgentRequest {
  probe.common.MessageEnvelope envelope = 1;
  string device_type = 2;
  string device_serial = 3;
  repeated ManagedSw managed_sw_list = 4;
  string rollout_channel = 5;    // "canary" / "live"
}

message ManagedSw {
  string sw_name = 1;
  string current_version = 2;    // SemVer
}

message HealthReport {
  probe.common.MessageEnvelope envelope = 1;
  string agent_id = 2;
  double cpu_usage = 3;
  double memory_usage = 4;
  double disk_usage = 5;
  repeated ManagedSw managed_sw_list = 6;
}

message UpdateCommand {
  probe.common.MessageEnvelope envelope = 1;
  string package_id = 2;
  string download_url = 3;
  string package_hash = 4;       // SHA-256
  string signature = 5;          // Ed25519
  string target_sw_name = 6;
  string target_version = 7;
}

message UpdateProgress {
  probe.common.MessageEnvelope envelope = 1;
  string agent_id = 2;
  UpdateState state = 3;
  string message = 4;
  double progress_percent = 5;   // 0.0 ~ 100.0
}

enum UpdateState {
  UPDATE_SAFETY_CHECK = 0;
  UPDATE_DOWNLOADING = 1;
  UPDATE_INSTALLING = 2;
  UPDATE_HEALTH_CHECK = 3;
  UPDATE_COMPLETED = 4;
  UPDATE_ROLLING_BACK = 5;
  UPDATE_FAILED = 6;
}
```

### 3.6 OrderService — `proto/order.proto`

**Provider:** 관제 서버 (수신측)
**Consumer:** 상위 시뮬레이션 서버, 외부 MES/WMS

```protobuf
syntax = "proto3";
package probe.order;

import "common.proto";

service OrderService {
  // Order 제출
  rpc SubmitOrder(SubmitOrderRequest) returns (SubmitOrderResponse);

  // Order 상태 조회
  rpc GetOrderStatus(GetOrderStatusRequest) returns (OrderStatus);

  // Order 상태 스트림 (서버 → 클라이언트)
  rpc StreamOrderStatus(StreamOrderStatusRequest) returns (stream OrderStatus);

  // Order 취소(아래 「상위의 취소」)
  rpc CancelOrder(CancelOrderRequest) returns (CancelOrderResponse);

  // 로봇을 기다리는 Order 의 우선순위 변경 (ADR-114)
  rpc ChangeOrderPriority(ChangeOrderPriorityRequest) returns (ChangeOrderPriorityResponse);

  // Order 의 목적지 변경(아래 「목적지 변경」)
  rpc ChangeOrderDestination(ChangeOrderDestinationRequest) returns (ChangeOrderDestinationResponse);
}
```

**주요 메시지:**

```protobuf
message SubmitOrderRequest {
  probe.common.MessageEnvelope envelope = 1;  // correlation_id = 상위의 external_id
  string order_source = 2;       // "MES" / "WMS" / "ORDER_SIM"
  OrderKind kind = 9;            // 비면 운반(TRANSPORT) · MOVE · JOB_TEMPLATE · SOFTWARE_UPDATE(gRPC 는 거절 — 콘솔 전용 ADR-048)
  string source_zone_id = 3;     // 운반
  string dest_zone_id = 4;       // 운반 · 이동
  string payload_type = 5;       // 운반
  OrderPriority priority = 6;
  string extra_json = 7;         // 상위의 불투명 JSON 오브젝트 (ADR-036, 구 extra_params 자리)
  repeated OrderStep steps = 8;  // 상위가 정한 단계(ADR-037) · 비면 관제가 계획
  string template_id = 10;       // JOB_TEMPLATE
  map<string, string> template_bindings = 11;
  string release_id = 12;        // 옛 자리 · 읽지 않음
  repeated string robots = 13;   // 옛 자리 · 읽지 않음
  string robot = 14;             // 로봇 지정(serial) · 종류 무관 · 보통 비움(관제가 고름) — ADR-035 Am.2
}

enum OrderPriority {
  LOW = 0;
  NORMAL = 1;
  HIGH = 2;
  URGENT = 3;
}

message StreamOrderStatusRequest {
  probe.common.MessageEnvelope envelope = 1;
  string order_id = 2;           // 상위의 external_id · 비면 모든 주문
  uint64 after_seq = 3;          // 재개 커서: 이 seq 뒤의 상태를 원장에서 차례로 다시 보낸 뒤 라이브 · 0 = 여는 스냅샷
}

message OrderStatus {
  probe.common.MessageEnvelope envelope = 1;
  string order_id = 2;           // Probe 발급 id
  string external_id = 8;        // 상위가 제출한 id (스트림 메시지를 상위가 짝지을 키)
  OrderState state = 3;
  repeated string linked_mission_ids = 4;
  string error_message = 5;
  RejectionReason rejection_reason = 6;  // state == ORDER_REJECTED 일 때만
  CancelKind cancel_kind = 7;            // state == ORDER_CANCELLED 일 때만 · BEFORE_START = 로봇에 나간 일이 없음(주문이 로봇을 지정했어도) · 답을 못 받은 지시는 나간 것으로 봄
  uint64 seq = 9;                // 관제 원장 순번(ADR-077) · 재시작을 넘어 증가 · 0 = 원장 밖
  EndReason end_reason = 10;     // 끝난 까닭(TASK-169 §3-b) · 보통 완료 · 거절에는 없음
  PayloadLocation payload_location = 11; // 끝났을 때, 그리고 취소를 거절한 답에 짐의 위치 · 접수 거절에는 없음 · 출발지와 목적지의 target 은 받기와 놓기의 포트(그 앞뒤로 로봇이 간 곳이 아님)
  EquipmentFailure equipment_failure = 12; // 핸드셰이크 실패로 끝났을 때
  CancelRefusal cancel_refusal = 13;     // 상위의 취소를 거절한 답(아래 「상위의 취소」)
}

message CancelRefusal {
  string message_id = 1;         // 어느 요청의 답인가 = 그 요청의 envelope.message_id · 없던 요청이면 빈칸
  CancelRefusalReason reason = 2;
}

enum CancelRefusalReason {
  CANCEL_REFUSAL_UNSPECIFIED = 0;
  CANCEL_REFUSAL_PAYLOAD_ABOARD = 1;        // 로봇이 짐을 싣고 있음
  CANCEL_REFUSAL_PAYLOAD_MAY_BE_ABOARD = 2; // 받는 · 놓는 도중이거나 짐이 어디 있는지 모름
}

// 끝난 까닭 — 집계 코드. 사람 정리 = 예외 대기 뒤 사람이 목적지로 옮겨 COMPLETED 로 끝남
enum EndReason {
  END_REASON_UNSPECIFIED = 0;  END_REASON_UPSTREAM_CANCEL = 1;  END_REASON_DEADLINE_EXCEEDED = 2;
  END_REASON_OPERATOR_CANCEL = 3;  END_REASON_TASK_FAILED = 4;  END_REASON_EMERGENCY_STOP = 5;
  END_REASON_CIRCUIT_BREAKER = 6;  END_REASON_RESTORED_UNCLAIMED = 7;  END_REASON_SOLUTION_STOP = 8;
  END_REASON_WORLD_SWAP = 9;  END_REASON_SETTLED_BY_PERSON = 10;
}

message PayloadLocation {
  PayloadPlace kind = 1;         // ORIGIN 출발 포트 · ON_ROBOT 로봇 위 · DESTINATION 도착 포트 · NAMED 사람이 적은 곳, 또는 다시 운반이나 정리 포트로 보내 내려놓은 곳 · UNKNOWN 모름
  string target = 2;             // ORIGIN · DESTINATION 의 노드 또는 포트
  string robot_id = 3;           // ON_ROBOT
  string place = 4;              // NAMED
}

enum OrderState {
  ORDER_RECEIVED = 0;
  ORDER_PROCESSING = 1;
  ORDER_COMPLETED = 2;
  ORDER_PARTIALLY_COMPLETED = 3;
  ORDER_FAILED = 4;
  ORDER_REJECTED = 5;            // 접수 거절 — 아무것도 시작하지 않음(ADR-034)
  ORDER_CANCELLED = 6;           // 상위 취소
  ORDER_DEADLINE_EXCEEDED = 7;   // 운반물 노출 기한 초과
  ORDER_EXCEPTION = 8;           // 예외 대기 — 끝이 아니다. 현장 정책이 켤 때만 보낸다(TASK-169)
}
```

**로봇 지정 `robot` (ADR-035 Amendment 2 · TASK-205 S2).** 비우는 것이 보통이다 — 누가 갈지는 관제가 정한다. 지정하면 관제는 그 로봇에게만 일을 주고, 연결된 로봇 중에 그 serial 이 없으면 다른 로봇으로 돌리지 않고 `REJECTION_UNKNOWN_ROBOT` 으로 거절한다. 짐을 든 로봇(받기로 끝난 주문이 짐을 남긴 로봇)은 자기를 지정한 주문만 받는다. **첫 받기 · 놓기가 놓기인 주문은 지정이 필수**다 — 짐이 이미 어느 로봇 위에 있고 그것을 아는 쪽은 상위이므로, 비우면 `REJECTION_DROP_WITHOUT_ROBOT` 으로 거절한다(앞에 이동 단계가 있어도 같다 · 받기가 먼저인 주문은 지정이 필요 없다). 이동 주문의 지정은 콘솔의 이동 지정과 같은 자리(`Move.robot`)에 담긴다.

**상위의 취소 `CancelOrder` (ADR-034 · ADR-035 Amendment 5 · TASK-270 S1).** 답 `accepted` 는 「다음 틱에 넘겼다」이고, 판정은 그 틱이 하여 상태 보고로 알린다. 짐이 로봇에 없으면 취소된다(`ORDER_CANCELLED`). 짐이 실려 있거나 실렸을 수 있으면 `payload_hold.on_cancel` 이 정한다. 거절하는 두 값이면 상태 줄 하나가 `cancel_refusal`(까닭 · 어느 요청의 답)과 `payload_location` 을 싣고 온다. 주문은 취소된 적이 없으므로 `state` 는 그대로다(`ORDER_PROCESSING`, 보류를 알리는 현장에서 보류 중이면 `ORDER_EXCEPTION`).

- 거절은 원장에 남아 `seq` 를 받는다. 끊긴 상위는 `after_seq` 로 이어 받는다. `GetOrderStatus` 의 답과 커서 없이 연 스트림의 첫 상태들에는 그 주문의 **마지막 거절**이 함께 실린다(뒤에 다른 상태가 나왔어도).
- 거절한 요청은 끝난 요청이다. 관제를 다시 켜도, 짐이 로봇에서 내려간 뒤에도 다시 판정하지 않는다. 같은 `message_id` 로 다시 보내도 같다. 새 `message_id` 는 새 요청이고 그때의 상태로 판정한다. 빈 `message_id` 는 보낼 때마다 새 요청이다.
- 거절하는 설정에서는 보류 중인 주문의 취소도 거절로 답하고 보류를 끝내지 않는다. `accept_hold` 에서만 두 번째 취소가 보류를 끝낸다(짐이 로봇에 없다고 확인된 때).
- 솔루션이 인계하기 앞에는 짐을 든 주문의 취소를 판정하지 않는다(현장의 설정을 아직 모름). 인계 뒤 첫 틱이 판정한다.
- 이 설정은 상위의 취소에만 듣는다. 사람이 콘솔에서 하는 취소, 솔루션의 정지, 도면 교체, 노출 기한은 상관없다.
- 운반물의 종류에 `on_cancel` 이 있으면 그것이 현장의 설정을 이긴다(TASK-270 S4 · 솔루션 `payloads.on_cancel` → `PayloadConfig.on_cancel` · 빈 값 = 현장의 설정). 취소를 판정하는 틱의 값을 쓰므로, 나중에 바꿔도 이미 거절한 취소의 처리는 그대로다. 관제가 모르는 낱말이면 현장의 설정을 따르고 `fleet_policy_keys_ignored` 가 `<운반물>.on_cancel=<낱말>` 로 말한다. 작업양식 주문은 운반물을 말하지 않으므로 늘 현장의 설정이다.

**주문의 짐이 아닌 짐 · 읽지 못한 짐 (ADR-115 D5 · D6 · TASK-218).**

- 운반물의 종류에 `on_mismatch` 가 있으면 그것이 현장의 `payload_hold.on_mismatch` 를 이긴다(솔루션 `payloads.on_mismatch` → `PayloadConfig.on_mismatch` · 빈 값과 모르는 낱말은 `on_cancel` 과 같음). `payloads.carry_unread` → `PayloadConfig.carry_unread` 를 켠 종류는 ID 를 읽지 못해도 멈추지 않는다.
- `put_away` 는 사람의 「다시 운반」과 같은 판정 · 같은 끝이다. 정리 포트로 가는 중에 온 `ChangeOrderDestination` 은 `NOT_ONE_DROP` 으로 거절한다. 다름을 안 뒤 로봇이 멈추기 전에 온 목적지 변경은 정리 포트를 이긴다.
- 정리 포트로 갈지는 다름을 안 때에 한 번 정한다. 갈 수 없어 기다리는 로봇은 뒤에 포트나 정책을 고쳐도 스스로 떠나지 않고, 상위의 목적지 변경이나 사람을 기다린다. 정리 포트로 가다가 멈췄거나 거기서 놓기가 실패한 로봇도 스스로 다시 가지 않는다. 고장 · 비상정지 · 사람의 보류 · 재시작 의심 · 받아들인 취소 · 기한 초과로 선 로봇은 다른 짐임을 알아도 움직이지 않는다.
- 로봇의 적재 센서(칸이 여럿이면 그 짐의 칸)가 비었다고 읽으면 떠나지 않고 `not_aboard` 로 기다린다.
- 솔루션이 정지하는 중이거나 로봇을 보낼 때가 아니면(말을 듣지 못함 · 자동이 아님 · 고장 · 비상정지 · 트립) 정하기를 미룬다. 미룬 출발은 짐이 아직 실려 있다고 볼 수 있을 때만 한다: 로봇의 적재 센서가 있음으로 읽거나, 센서가 없고 `payload_hold.min_grade` 가 `L3` 일 때다. 아니면 떠나지 않고 `not_aboard` 로 기다린다(서 있는 동안 사람이 짐을 내렸을 수 있음).
- 알람 `order_payload_id_mismatch` 는 갈 곳이 정해져 나르는 동안 `Caution`, 그 밖에는 `Warning` 이다. `Caution` 의 `variant` = `carried_on`(`carry_on` 이라 원래 목적지로 그대로 나르는 중) · `sent_on`(상위의 목적지 변경이나 사람의 「다시 운반」으로 나르는 중 · `goes_to` = 그 자리). 받기를 마치기 전에 갈 곳을 들은 때부터이고, 가다가 멈추면 `Warning` 으로 돌아온다.
- 그 알람이 `Warning` 일 때의 `variant` = `put_away`(옮기는 중 · 다름을 안 때부터 로봇이 받기를 마치고 떠날 때까지도 같음) · `no_port` · `unknown_port` · `port_unusable` · `cannot_put_down` · `no_way` · `not_one_drop` · `not_aboard` · `held_otherwise`(로봇이 다른 까닭으로 서 있음) · `stopped_on_the_way`(가다가 멈추거나 놓기가 실패함) — 뒤의 아홉은 옮기지 않고 기다리는 까닭이다. `put_away_at` = 그것을 정한 때의 포트. `variant` 가 없으면 갈 곳을 기다리거나, 다른 까닭으로 선 것이거나, 정하기를 미루는 중이다.
- ID 를 기다리는 보류에 로봇의 판독이 늦게 오거나, 인계 전에 사람이 ID 를 넣어 두었으면 관제가 그 자리에서 다시 판정한다(인계 전에는 말만 간직한다). 주문의 짐이면 로봇이 나설 수 있고 짐이 아직 실려 있다고 볼 수 있을 때 스스로 이어 가고, 아니면 `waits_for` 없이 `can_resume` 인 줄로 사람의 재개를 기다린다(`cause` 는 `payload_unread` 그대로). 다른 짐이면 `payload_mismatch` 가 되고, 정리 포트로는 미룬 출발과 같은 조건으로 간다.
- 알람 `order_payload_id_unread` 는 사람을 기다리면 `Warning`, 확인 없이 나르는 동안은 `Caution` 이고 `variant` = `carried_on` 이다.
- `GET /missions/held` 의 줄에 `on_mismatch` 가 있다. 사람이 ID 를 넣기를 기다리는 줄(`waits_for` = `payload_id`)에만 있고, 주문의 것과 다른 ID 를 넣으면 할 일을 관제가 푼 값이다: `wait` · `put_away` · `carry_on`. 종류의 값이 현장 값보다 먼저이고, `put_away` 라도 쓸 수 있는 정리 포트가 없거나 로봇이 다른 까닭으로 서 있거나 주문이 이미 끝났거나(받아들인 취소 · 기한 초과) 할 일이 더 남았으면 `wait` 다. `carry_on` 인데 ID 를 알아도 스스로 이어 가지 않으면(고장 · 비상정지 뒤 · 취소되어 둘 곳을 기다림) 값이 비며, 콘솔은 정해진 처리를 따른다고만 말한다. 길과 그 로봇이 내려놓을 수 있는지는 떠날 때 보므로, `put_away` 여도 기다리게 될 수 있다.
- `GET /missions/held` 의 줄에 `not_put_away`(위의 까닭 낱말), 로봇 프레임의 `redirect` 에 `put_away`(참이면 사람이 아니라 설정이 보낸 것 · `by` 는 빔)가 있다. 원장에는 사람 없는 이벤트 `PayloadPutAway`(`mission_id` · `robot_id` · `place` · `cause`)가 남는다.
- 옛 관제에 새 값을 넘기면 위 「현장 옵션」의 규칙 그대로다: `on_mismatch` 를 알지만 `put_away` 를 모르는 관제는 인계를 `INVALID_ARGUMENT` 로 거절하고, `put_away_at` 은 모르는 키라 무시하고 `fleet_policy_keys_ignored` 로 말한다. `PayloadConfig` 의 새 칸은 모르는 관제가 말없이 건너뛴다(프로토콜 버퍼의 규칙).

**목적지 변경 `ChangeOrderDestination` (ADR-035 Amendment 5 · TASK-270 S2).** 상위가 주문의 짐을 다른 곳에 내리게 한다. 취소를 거절당한 적이 없어도 되고, 짐을 싣기 앞 · 나르는 중 · 보류 중 언제든 받는다. 답이 곧 판정이다: `accepted` 면 변경이 원장에 적혔고 이미 듣는다. 거절하면 주문의 어느 것도 바뀌지 않는다.

```protobuf
message ChangeOrderDestinationRequest {
  probe.common.MessageEnvelope envelope = 1;  // 다시 보내면 같은 message_id
  string external_id = 2;
  string destination = 3;        // 제출 때와 같은 이름(`order_targets` 옵션을 거쳐 읽음)
}

message ChangeOrderDestinationResponse {
  probe.common.MessageEnvelope envelope = 1;
  bool accepted = 2;
  DestinationRefusal refusal = 3; // accepted 가 거짓일 때만
}
```

| `DestinationRefusal` | 뜻 · 상위가 할 일 |
|---|---|
| `UNKNOWN_ORDER` · `ENDED` | 그 이름의 주문이 없음 · 끝났거나 끝나는 중 |
| `NOT_TAKEN_IN` | 아직 틱이 들이지 않았거나, 관제가 다시 켜진 뒤 현장을 아직 받지 못함 → 다시 보냄 |
| `UNAVAILABLE` | 그런 자리가 없음 · 꺼짐 · 내주기만 하는 포트 · 그 로봇이 일할 수 없는 포트(무선 모듈 · 도크). 새 주문의 목적지와 같은 판정 |
| `NO_ROUTE` | 로봇이 선 자리(달리는 중이면 길을 바꿀 수 있는 자리)에서 갈 길이 없음 |
| `HANDOVER_STARTED` | 원래 목적지에서 놓기를 보냈거나 시작함(로봇이 아직 답하지 않았어도) |
| `NOT_CONFIRMED_ABOARD` | 보류 중이고 짐이 로봇에 있는지 모르거나, 관제가 거듭 죽어 따로 둔 주문 → 사람이 확인한 뒤 다시 보냄 |
| `NOT_ONE_DROP` | 남은 일이 「한 곳에 내리기」 하나가 아님: 놓기 여럿 · 짐을 둘 이상 다루는 작업양식이나 단계로 적은 이동 · 놓기 뒤의 단계 · 짐 없는 이동 · 사람이 「다시 운반」으로 이미 보낸 짐 |

- **싣기 앞**이면 내릴 곳만 바뀌고 로봇은 하던 일을 그대로 한다(받기도 끊지 않는다). **나르는 중**이면 로봇은 경로를 바꿔도 되는 자리(ADR-106)에서 새 길을 받는다. 이미 길 끝까지 내준 로봇은 원래 자리까지 간 뒤 거기서 떠난다. 그동안 원래 자리에 내리라는 지시는 나가지 않는다. **보류 중**이면 다시 움직이고 로봇의 회로 차단이 풀린다.
- 새 자리에서는 그 자리의 설비 규약으로 내린다. 끝은 `ORDER_COMPLETED`(까닭 없음 · 짐의 자리 = 새 목적지). `accept_hold` 로 이미 취소를 받은 주문은 `ORDER_CANCELLED` · 까닭 `UPSTREAM_CANCEL` · 짐의 자리 = 새 목적지로 끝난다. 기한 초과로 보류된 주문도 새 자리에 내린 뒤 `ORDER_DEADLINE_EXCEEDED` 로 끝난다.
- 지금의 목적지를 다시 말하면 받음이고 아무것도 바뀌지 않는다. 상위의 취소 때문에 둘 곳을 기다리며 선 주문(`refuse_wait` · `accept_hold`)에는 「그리로 가라」가 된다. 고장 등 다른 까닭의 보류는 그대로다.
- **목적지로 보는 자리**(목적지 변경 · 사람의 「다시 운반」 · 정리 포트가 같은 답을 쓴다): 운반 주문 = 마지막 놓기(단계가 없으면 적힌 목적지). 작업양식 주문과 단계로 적은 이동 주문 = 놓기가 하나이고 그 앞의 받기가 많아야 하나일 때 그 놓기. 그보다 많으면 어느 짐의 자리인지 정해지지 않으므로, 앞의 짐을 이미 내렸어도 보내지 않고 사람이 정리한다. 작업양식 주문의 목적지를 바꾸면 주문의 단계만 바뀌고 작업양식의 이름과 채운 값은 처음 그대로 남는다. 콘솔의 주문 줄 `destination` 도 이 자리다.
- 같은 `message_id` 는 두 번 실행하지 않는다. 앞의 요청 뒤에 목적지가 또 바뀌었어도 되돌리지 않는다. 기억하는 요청은 주문마다 16 개이고 우선순위 변경과 함께 센다. 거절된 요청은 기억하지 않아 다시 판정한다.
- 상위 시뮬레이터(TASK-270 S3)는 취소를 거절당하면 시나리오의 `cancel_destination`(비면 그 주문의 출발지)으로 바꿔 달라고 한다. 답을 잃거나 `NOT_TAKEN_IN` · `NOT_CONFIRMED_ABOARD` 면 같은 `message_id` 로 다시 보낸다(1 · 2 · 4 · 8 초, 그 뒤 10 초마다 · 모두 30 번). `UNAVAILABLE` 이면 원래 목적지를 새 요청으로 한 번 말해 그대로 나르게 한다. 나머지 까닭이면 멈춘다.
- 주문이 처음 적은 목적지는 원장의 `OrderReceived` 에, 변경은 `DestinationChanged`(`from` · `to` · 보류에서 다시 움직인 로봇 `resumed_robot_id`)에 남는다.

**이동은 도크 안으로 가지 않는다 (ADR-094 D12-a · #311).** 단계 없는 이동 주문의 목적지나 이동 단계가 도크의 포트 또는 접점 노드를 가리키면 `REJECTION_MOVE_INTO_DOCK`(15)으로 거절한다 — 로봇은 그 포트의 받기 · 놓기(핸드셰이크)로만 도크에 들어간다. 도크 옆에 세우려면 진입 노드로 이동한다. 받기 · 놓기 없이 작업지시만 도크의 포트를 가리키는 자리는 진입 노드에서 한다(거절하지 않는다).

**현장 옵션 — `policy_json` (TASK-252 · 정본 = `probe-fleet-interface` `policy` 모듈).** 솔루션 정책 문서 하나가 현장 옵션 전부를 든다. 없는 키는 기본값이다. **Solution 은 저장 · 승격 때** 정본 어휘 밖 값 · 범위 밖 값 · 모르는 키를 `422`(다른 본문 검사와 같은 코드)로 거절하고 어느 키인지 말한다. 그 전에 저장된 정책은 승격 게이트가 읽는다 — 어휘 · 범위 밖 = `policy_valid`(막음) · 모르는 키 = `policy_keys_known`(권고). **관제는 인계(`InitFleet`) 때** 어휘 밖 · 범위 밖 값은 `INVALID_ARGUMENT` 로 거절하고, 모르는 키는 받되 무시한 키를 로그와 Warning 알람 `fleet_policy_keys_ignored` 로 남긴다(버전이 어긋난 Solution 과도 인계가 깨지지 않게 · 조용히 묻지는 않게). 관제가 지금 적용한 값(기본값을 채운 결과 · 출처 · 배포 조율 값)은 `GET /policy/applied`.

| 키 | 값 | 기본 | 뜻 |
|---|---|---|---|
| `payload_hold.min_grade` | `L1` · `L2` · `L3` | `L2` | 운반물이 로봇 위에 그대로 있다고 사실로 인정할 최저 근거(ADR-035 Am.6). 로봇 센서가 짐을 읽으면 값과 관계없이 원인이 풀릴 때 스스로 재개하고, 센서가 없으면 `L3` 만 스스로 재개한다. 짐을 모르거나 받기 · 놓기가 실패한 보류는 언제나 사람을 기다린다 |
| `payload_hold.exception_report` | `silent` · `notify` | `silent` | `notify` = 예외 대기에 들 때 `ORDER_EXCEPTION`(사유 · 운반물 위치 동봉), 다시 돌 때 `ORDER_PROCESSING` |
| `payload_hold.on_stop` | `inherit` · `wait` | `inherit` | 정상 정지가 예외 대기를 기다리는가. 즉시 정지는 늘 승계 |
| `payload_hold.on_cancel` | `refuse_continue` · `refuse_wait` · `accept_hold` | `refuse_continue` | 짐이 실려 있거나 실렸을 수 있는 주문을 상위가 취소할 때(ADR-035 Am.5). `refuse_continue` = 거절하고 하던 일을 그대로 함 · `refuse_wait` = 거절하고 갈 수 있는 가까운 대기 노드에서 보류로 섬(없으면 멈춘 자리에 서고, 대기 노드가 비면 감 · 받기와 놓기는 끊지 않음) · `accept_hold` = 취소를 받고 멈춘 자리에서 보류 |
| `payload_hold.on_mismatch` | `wait` · `put_away` · `carry_on` | `wait` | 로봇이 읽은 짐이 주문의 `payload_id` 와 다를 때(ADR-115 D5). `wait` = 대기 노드에서 둘 곳을 기다림 · `put_away` = 정리 포트로 옮겨 내려놓음(갈 수 없으면 `wait` 와 같음) · `carry_on` = 원래 목적지로 나르고 완료. 앞의 둘은 짐을 둔 뒤 `ORDER_FAILED` · `PAYLOAD_MISMATCH` |
| `payload_hold.put_away_at` | 포트 id | 없음 | 정리 포트. 라벨이 아니라 id 만 듣는다. 빈 문자열은 거절하고, 없앨 때는 키를 뺀다 |
| `order_targets` | `id` · `auto` | `auto` | 주문이 자리를 부르는 이름 — `id` = 노드 · 포트 id 만 · `auto` = id 먼저, 없으면 그 라벨을 가진 포트 하나(ADR-037) |
| `charge.when_done` | `wait_node` · `stay` | `wait_node` | 충전을 마치고 일이 없는 로봇이 충전기를 비우고 대기 노드로 가는가(ADR-095) |
| `charge.low_soc` | 0 – 1 | 0.3 | 쉬는 로봇을 충전하러 보내는 충전량(이하) |
| `charge.target_soc` | 0 – 1 · `low_soc` 보다 큼 | 0.9 | 충전을 끝내고 충전기를 놓는 충전량 |
| `charge.release_for_work_soc` | 0 – 1 | 0.8 | 일할 로봇이 없을 때 충전 중 로봇을 그 일에 풀어 줄 최소 충전량(TASK-215 S12) |
| `work.when_done` | `wait_node` · `stay` | `wait_node` | 일을 마친 로봇이 그 모델이 쓸 수 있는 대기 노드로 가는가(ADR-104) |
| `traffic.release_nodes` | 1 – 10 | 3 | 막는 것이 없을 때 로봇에게 길을 몇 노드 앞까지 내주는가. 멈추는 거리가 더 길면 그만큼 내준다. 키우면 다른 로봇이 쓸 노드를 더 잡고, 이미 내준 길에 들어선 로봇은 그림자와 로봇의 스캐너만이 막는다(ADR-103 D2) |
| `traffic.reroute_after_s` | 정수 초 ≥ 0 | 0 | 길을 막고 비킬 수 없는 로봇을 돌아가기 전에 기다리는 시간(ADR-103) |
| `traffic.laden` | `gives_way` · `holds` | `gives_way` | 짐을 든 로봇도 마주 본 상대에게 양보하는가(ADR-103) |
| `traffic.give_way_to` | `wait_node` · `free_node` | `free_node` | 양보 · 비켜 세우기에 빈 대기 노드가 없을 때 다른 로봇의 길 밖 일반 노드로 물러나는가(ADR-103 D5) |
| `stop.unstarted` | `cancel` · `hold` | `cancel` | 정상 정지 때 시작하지 않은 작업 — `cancel` = 취소하고 상위에 알림 · `hold` = 다음 솔루션에 넘김 |
| `restart.quarantine` | `on` · `off` | `on` | 관제가 두 번 잇달아 일찍 죽었을 때 그때 돌던 주문을 격리하는가. 기동 때 판단하므로 **직전 인계에 적용된 값**을 원장에서 읽는다 |

---

## 4. MQTT 계약 (VDA5050 3.0.1)

관제 서버와 다른 회사 로봇 사이의 통신이다. 구현 = `plugins/adapters/interfaces/probe-fleet-interface-vda5050` · 설계와 까닭 = [TASK-142](../04_implementation/tasks/TASK-142.md) §3 · 메시지의 정본 = 표준의 스키마(`data/vda5050/3.0.1/`). 이 절은 **표준이 현장에 맡긴 것과, 표준 가운데 관제가 쓰는 부분**만 적는다. 우리 로봇의 채널(conduit)은 §4.7 이다.

### 4.1 토픽 구조

```
/tenants/{로봇 id}/vda5050/{topic}
```

- `{로봇 id}` = 관제에 등록된 로봇의 UUID 를 **하이픈 없이** 쓴 것. 로봇 인증서의 Organization 과 글자 그대로 같아야 한다. 브로커는 이 앞부분으로 로봇을 제 토픽 안에 가둔다(ADR-053).
- `vda5050` 은 고정이다. 표준은 토픽의 앞부분을 현장에 맡기므로 로봇 쪽 설정으로 맞춘다. 앞부분을 바꿀 수 없는 로봇의 중계는 2차(TASK-265)의 몫이다.
- 브로커는 관제마다 하나이므로 관제를 가르는 자리는 없다. 일련번호 · 제조사 · 버전은 메시지의 머리말에 있다.

### 4.2 토픽 목록

| 토픽 | 방향 | QoS | Retained | 관제가 쓰는가 |
|------|------|-----|----------|------|
| `connection` | 로봇 → 관제 | 1 | 예 | 쓴다. 유언 = `CONNECTION_BROKEN` |
| `factsheet` | 로봇 → 관제 | 0 | 예 | 쓴다. 없으면 청하고, 올 때까지 일을 주지 않는다 |
| `state` | 로봇 → 관제 | 0 | 아니오 | 쓴다 |
| `order` | 관제 → 로봇 | 0 | 아니오 | 쓴다. 로봇이 받았다고 말할 때까지 같은 내용으로 다시 보낸다 |
| `instantActions` | 관제 → 로봇 | 0 | 아니오 | 쓴다 |
| `visualization` | 로봇 → 관제 | 0 | 아니오 | 읽지 않는다 |
| `zoneSet` · `responses` | 관제 → 로봇 | 0 | 아니오 | 보내지 않는다(TASK-265) |

표준에 없는 토픽은 쓰지 않는다. 초안에 있던 `worldSync` 는 만들지 않았다.

### 4.3 프로토콜 헤더

모든 메시지의 최상위에 `headerId`(토픽마다 1 씩 늘어남) · `timestamp`(ISO 8601 UTC) · `version`(관제는 `3.0.1`) · `manufacturer` · `serialNumber` 가 있다. 로봇이 말하는 `serialNumber` 가 등록된 것과 다르면 알람을 세우고 일을 주지 않는다.

관제는 너그럽게 읽는다. 모르는 칸은 무시하고, 모르는 값은 「모름」으로 읽어 보고 전체를 버리지 않는다.

### 4.4 주요 메시지 구조

#### 4.4.1 order

- 노드의 `sequenceId` 는 짝수, 엣지는 홀수다. 관제가 허가한 구간은 `released: true`(base), 나머지는 `false`(horizon)다.
- 허가가 늘면 `orderUpdateId` 를 하나 올리고 마지막 허가 노드부터 다시 보낸다. 다음 갱신은 로봇이 앞의 것을 받았다고 말한 뒤에만 보낸다.
- 로봇이 factsheet 에 적은 배열 상한을 지킨다. 긴 길은 나눠 보낸다.
- 노드 = `nodePosition`(`x` · `y` · `theta` · `mapId`) · `actions`. 엣지 = `maximumSpeed` · `orientation` · `orientationType` · `trajectory`(곡선 링크만).
- 링크에 속도 제한 · 방향 · 곡선이 있는데 로봇의 factsheet(`optionalParameters`)가 그 칸을 읽는다고 하지 않으면, 그 길의 배차를 거절한다.

| 관제의 일 | 마지막 노드의 동작 | 매개변수 |
|---|---|---|
| 주행 | 없음 | — |
| 싣기 · 내리기 | `pick` · `drop`(`HARD`) | `stationName` = 포트 이름 · `loadType` = 짐 종류 · 상위가 붙인 값(같은 이름이면 상위의 값 하나만) |
| 충전 | `startCharging`(`HARD`) | 없음. 관제가 `stopCharging` 을 보낼 때까지 충전한다 |
| 그 밖의 작업 | 작업 종류의 이름 그대로 | 싣기 · 내리기와 같음 |

`stationName` · `loadType` 은 로봇의 factsheet 가 그 동작의 매개변수(`actionParameters`)로 적은 것만 보낸다. 표준은 적지 않은 매개변수가 온 주문을 통째로 거절하게 한다. 상위가 직접 붙인 값은 가리지 않고 싣는다: 이름은 상위와 로봇 제조사의 것이고, 로봇이 거절하면 까닭이 보인다. `stationName` 을 받지 않는 로봇에는, 노드의 포트가 하나면 빼고 보내고 여럿이면(포트에 `level` 이 있음) 까닭을 말하며 배차를 거절한다. `nodePosition` 은 로봇이 적지 않아도 보낸다. 스스로 길을 찾는 로봇이 노드를 찾을 다른 방법이 없다.

#### 4.4.2 instantActions

| 동작 | 언제 보내는가 |
|------|------|
| `cancelOrder` | 작업을 거둘 때. factsheet 가 `orderId` 를 받는다고 한 로봇에는 적는다. 아니면 이름 없이 보낸다(아래) |
| `startPause` | 교통 정지 · 관제의 비상정지 |
| `stopPause` | 교통 정지를 풀 때만. 사람이 세운 로봇에는 보내지 않는다 |
| `stopCharging` | 관제가 충전을 끝낼 때 |
| `stateRequest` | 2 초 동안 `state` 가 없을 때. 로봇의 `minimumStateInterval` 보다 자주 청하지 않는다 |
| `factsheetRequest` | factsheet 가 없을 때 |
| `clearInstantActions` | 로봇의 즉시 동작 목록에서 끝난 것을 지울 때 |
| `initializePosition` | 사람이 콘솔에서 로봇의 자리를 찍었을 때(§4.10). factsheet 의 `INSTANT` 동작에 있는 로봇에만 보낸다 |

표준의 다른 즉시 동작(로그 · 종료 · 인증서 교체 · 지도 받기와 켜기)은 보내지 않는다.

**이름 없는 `cancelOrder`** 는 닿는 때에 로봇이 가진 주문을 끝낸다. 늦게 닿은 것이 다음 주문을 끝내지 않게 넷을 지킨다.

- 보낼 때마다 동작 id 가 다르다. 2 · 4 · 8 초 간격으로 다시 보내고(거절당하면 10 초 뒤), 로봇이 `RUNNING` 이라고 말하는 동안은 보내지 않는다.
- 마지막에 보낸 것을 로봇이 `FINISHED` · `FAILED` 로 말하고 앞에 보낸 것도 하고 있지 않을 때까지 다음 주문을 보내지 않는다(`busy`). 앞 주문이 어떻게 끝났든 같고, 앞 주문의 끝은 기다리지 않고 바로 알린다. 10 초를 넘으면 알람 `VDA5050_CANCEL_UNANSWERED` 가 선다. MQTT 는 한 토픽 안의 순서만 지키므로, 마지막 것이 닿았으면 앞의 것은 이미 닿았거나 없어졌다.
- 로봇이 `state` 에 끝나지 않은 `cancelOrder` 를 하나라도 적고 있으면, 어느 주문의 것이고 누가 보냈든 다음 주문을 보내지 않는다(`busy`). 관제를 다시 켜기 전에 보낸 취소도 로봇이 적고 있으면 이것으로 안다. 다시 켠 관제가 모르는 것은 보냈지만 로봇이 아직 목록에 적지 않은 취소뿐이다. 일 없이 선 로봇이 10 초 안에 끝내지 않으면 `VDA5050_CANCEL_UNANSWERED`(변형 `before_restart`)가 서고, 끝내면 풀린다. 이미 하고 있는 주문은 그대로 둔다.
- 로봇이 다른 곳의 주문을 하고 있거나, 주문이 끝난 뒤 사람이 로봇을 맡고 있으면 보내지 않는다.

#### 4.4.3 state

| 칸 | 관제가 읽는 뜻 |
|------|------|
| `orderId` · `orderUpdateId` · `lastNodeSequenceId` · `nodeStates` · `edgeStates` | 어느 주문을 어디까지 갔는가. 남은 노드와 엣지가 없고 동작이 모두 `FINISHED` 면 완료 |
| `actionStates` · `instantActionStates` | 동작마다의 진행 · 실패 |
| `mobileRobotPosition` · `velocity` · `driving` | 자리와 움직임 |
| `maps` | 관제의 지도가 `ENABLED` 인가. 아니면 일을 주지 않는다 |
| `powerSupply` | 잔량(%)과 충전 중. 잔량이 없으면 「모름」이라 일을 주지 않는다(ADR-114 D1) |
| `loads` | 짐이 있는가. 칸이 없으면 모름 |
| `paused` | 섰는가. 누가 세웠는지는 관제가 보낸 동작의 번호로 가른다 |
| `operatingMode` | `AUTOMATIC` = 자동 · `SEMIAUTOMATIC` = 반자동 · `MANUAL` · `INTERVENED` = 수동 · `SERVICE` · `TEACH_IN` = 정비 · `STARTUP` = 모름 |
| `safetyState` | 비상정지. 관제는 읽기만 한다 |
| `errors` | `WARNING` → 주의 · `URGENT` → 경고 · `CRITICAL` → 위험 · `FATAL` → 그 로봇의 고장. 다른 로봇을 세우지 않는다 |

**시키지 않았는데 비운 주문** — 남은 노드가 없고 끝에 닿지 않은 주문을 어댑터는 둘로 가른다(ADR-018 #645).

| 끝난 까닭 | 언제 | 관제 |
|------|------|------|
| `taken_over` | `operatingMode` 가 `MANUAL` · `INTERVENED` · `SERVICE` · `TEACH_IN` 이거나 바로 앞 보고에서 그랬음 · `lastNodeId` 가 비었음 · 비우는 것을 듣지 못했음(관제가 꺼졌거나 10 초 넘게 끊김). 마지막 노드에 닿기 전에만 | 실패가 아니다. 같은 로봇이 일을 받을 수 있게 되면 선 자리에서 다시 내보낸다 |
| `path_dropped` | 자동인 채로 듣는 앞에서 비웠음 · 취소를 거절한 뒤 비웠음 | 실패. 짐이 있거나 모르면 사람에게 보류 |

마지막 노드에 닿은 뒤 비운 주문의 싣기 · 내리기는 어느 까닭이든 `taken_over` 가 아니다: 어디까지 했는지 보고만으로는 알 수 없다. 동작이 모두 `FINISHED` 면 그 뒤 사람이 로봇을 몰고 가 `lastNodeId` 가 비었어도 완료다.

로봇은 바뀔 때마다, 바뀌지 않으면 30 초마다 보낸다. **`minimumStateInterval` 이 10 초 이상인 로봇에는 일을 주지 않는다.**

#### 4.4.4 connection

로봇은 붙을 때 유언을 `CONNECTION_BROKEN` 으로 걸고 `ONLINE` 을, 스스로 끊을 때 `OFFLINE` 을 발행한다. 끊긴 로봇은 이미 허가된 끝까지 간다.

#### 4.4.5 factsheet

관제가 읽는 칸 = `seriesName` · `mobileRobotKinematics` · 최대 속도와 가감속 · 배열 상한 · `minimumStateInterval` · `optionalParameters` · `mobileRobotActions`. 로봇이 할 수 있다고 적지 않은 동작이 든 일은 주지 않는다.

### 4.5 Probe ↔ VDA5050 매핑

바꾸는 곳은 어댑터 하나다. 관제 핵심에는 「VDA5050 이면」이라는 갈래가 없다.

| Probe | VDA5050 | 비고 |
|----------------------|-------------------|----------|
| 배차(`TaskSpec`)와 허가 연장 | `order` 와 그 갱신 | §4.4.1 |
| `Interrupt::CancelTask` | `cancelOrder` · 충전이면 `stopCharging` | 10 초 안에 끝나지 않으면 알람 |
| `Interrupt::Pause` · `Resume` | `startPause` · `stopPause` | 사람이 건 정지는 풀지 않는다 |
| `Interrupt::EmergencyStop` | `startPause` | 표준에는 관제가 거는 비상정지가 없다. 알람(`VDA5050_STOPPED_BY_PAUSE`)은 「일시 정지로 세움」이라고 말한다 |
| `FleetInterfacePort::release_stop` | 없음 | 선 채로 두고, 전체 재개 때 `stopPause` 를 보낸다(§4.11) |
| `FleetInterfacePort::send_pose` | `initializePosition` | §4.10 |
| `Interrupt::SpeedCap` | 없음 | 받지 않는 로봇이라고 알린다. 링크의 속도 제한은 엣지의 `maximumSpeed` 로 나간다 |
| 로봇의 인계(`RobotAnnounce`) | `connection` + `factsheet` | 관제의 인계는 어댑터가 대신 받는다 |
| `RobotStateUpdated` · `RobotTaskEvent` | `state` | §4.4.3 |

**이 로봇에 주지 않는 일**

- 설비가 허가한 뒤에 들어가야 하는 포트의 일(신호 규약의 매체가 `NONE` 이 아닌 포트 · ADR-094 D5). **그런 충전기에서의 충전도 같다.** 명단에는 신호 장착(`pio_ir` · `pio_rf`)을 적지 않는다.
- 로봇이 문과 신호를 주고받아야 하는 길.
- 짐칸(슬롯)을 이름으로 지정한 일.

> ⚠ **일시 정지만 누르고 로봇 곁에서 일하면 안 된다.** 표준에는 정지가 하나뿐이라, 교통 정지로 이미 서 있는 로봇에 사람이 다시 누른 일시 정지는 관제에 보이지 않는다. 교통이 풀리면 로봇이 함께 움직일 수 있다. 곁에서 일할 때는 로봇을 수동 모드로 바꾸거나 비상정지를 누른다.

**알람** — 어댑터가 세우는 알람의 코드는 `VDA5050_` 으로 시작한다: `NO_FACTSHEET` · `SERIAL_MISMATCH` · `MAP_NOT_ENABLED` · `REPORTS_RARELY` · `CANCEL_UNANSWERED` · `EMERGENCY_STOPPED` · `STOPPED_BY_PAUSE` · `STOP_NOT_TAKEN` · `PAUSED_AT_ROBOT` · `PAUSE_NOT_TAKEN` · `PAUSE_NOT_ENDED`.

### 4.6 MQTT 브로커 구성

| 항목 | 값 |
|------|-----|
| 브로커 | 관제 서버에 내장한 rumqttd. 이 저장소에서 고친 판(`vendor/rumqttd` · ADR-053 Amendment 2)이다 |
| 누가 거는가 | 로봇이 관제의 `CONDUIT_MQTT_LISTEN` 으로 건다. conduit 로봇과 같은 문이다 |
| MQTT 버전 | 3.1.1 |
| 메시지 하나의 상한 | 1 MB(두 채널이 같음) |
| TLS · 인증 | mTLS. 로봇은 클라이언트 인증서로만 인증한다. 평문은 개발용이고 토픽을 가두지 않는다 |

### 4.7 conduit — 레이아웃 꾸러미 알림 · 보고 · 디스패치 참조 (ADR-052 · ADR-087 · ADR-088)

conduit 은 VDA5050 이 아닌 Probe 의 공개 로봇 채널(L0)이다. **정본 = `plugins/adapters/interfaces/probe-fleet-interface-conduit/proto/conduit.proto`** — 이 절은 레이아웃 꾸러미에 닿는 칸만 적는다. 바이트를 받는 HTTPS 는 §3.3.1.

**전송** — MQTT 는 로봇 테넌트 아래 토픽 `/tenants/{로봇 id · 하이픈 없는 32 자리}/conduit/{leaf}`(브로커가 인증서의 Organization 으로 가둔다 · ADR-053), gRPC 는 같은 메시지의 `Conduit` 서비스다(관제가 로봇에 붙고 · 로봇이 `StreamAnnounce` 로 알리고 · 관제가 `Init` · `Sync` 를 부른다). 토픽 이름은 conduit 어댑터의 `*_topic` 함수가 정본이다.

| leaf | 방향 | retained | 레이아웃 몫 |
|------|------|----------|-------------|
| `announce` | 로봇 → 관제 | 예 | 연결 · 부팅마다. 관제는 모든 알림에 인계 전체(`init`)로 답한다 |
| `init` | 관제 → 로봇 | 아니오 | `InitRobot.layout_current` · `layout_next` · `layout_generation` |
| `sync` | 관제 → 로봇 | 아니오 | `SyncRobot` 범위 `layout` = `LayoutSync {current, next}` |
| `state` | 로봇 → 관제 | 예 | `RobotState.layout_active`(18) · `layout_ready`(19) |
| `cmd` | 관제 → 로봇 | — | `DispatchRequest.route`(10) · `layout`(11) |
| `ack` | 로봇 → 관제 | — | `DispatchAck.reason = "layout_mismatch"` |
| `settings` | 로봇 → 관제 | 예 | 없음 — 로봇 설정의 보고(§4.9) |

`init` · `sync` 를 retained 로 두지 않는 이유 = 로봇은 연결마다 알리고 관제는 알림마다 인계 전체로 답하므로, 돌아온 로봇은 그때의 최신 인계를 받는다(ADR-087 D3 초안의 「retained 알림 토픽」은 ADR-088 의 인계로 대체됐다).

**메시지**

| 메시지 · 칸 | 뜻 |
|-------------|-----|
| `BundleNotice {kind, map, hash, size, url}` | 꾸러미 알림. `kind` = `"layout"` · `hash` = 바이트의 SHA-256(16 진) · `size` = 바이트 수 · `url` = `{base}/files/v1/{kind}/{hash}`(§3.3.1). **`url` 이 빈 값** = 꾸러미 리스너를 열지 않은 관제 — 로봇은 받으러 가지 않고 이미 들고 있는 것만 켤 수 있다 |
| `InitRobot.layout_current`(5) | 켤 레이아웃 — 쥔 일이 없을 때 켠다 |
| `InitRobot.layout_next`(6) | 받아 검증만 하고 켜지 않을 레이아웃(예약). 인계는 관제 선반이 든 `current` · `next` 를 그대로 싣는다 |
| `InitRobot.layout_generation`(11) | 인계가 실은 레이아웃 범위의 세대 — 지금 0. 같은 범위의 `SyncRobot` 은 이보다 높은 세대만 적용된다 |
| `SyncRobot {hash, layout: LayoutSync, fleet_epoch, generation}` | 운행 중의 레이아웃 변경. 로봇은 **그 부팅의 인계를 받은 뒤 · 같은 관제 실행(`fleet_epoch`) · 쥔 세대보다 높을 때만** 적용하고, 범위의 마지막과 같은 `hash` 면 할 일이 없다. 관제의 `hash` = `"<current 해시>|<next 해시>"` |
| `RobotState.layout_active`(18) · `layout_ready`(19) | 켠 것 · 받아 검증했지만 켜지 않은 것. 각 `LayoutSlot { LayoutRef layout }` — **메시지가 없음 = 그 칸을 모르는 로봇**, **메시지는 있고 `layout` 이 없음 = 아직 아무것도 없는 로봇**. 빈 `hash` 의 `LayoutRef` 는 「없음」으로 읽는다 |
| `RobotState.awaits_route`(41) | 작업은 쥐고 있으나 그 길 위에 서 있지 않다: 사람이 옮겼다. 서서 새 길을 기다린다. 길 위인지는 로봇만 판정하고, 관제는 로봇이 자동일 때만 이 말을 듣고 작업을 거두어 같은 로봇에 선 자리에서 다시 내보낸다. 새 길을 받거나 제자리로 돌아오거나 작업이 끝나면 거짓. 알람이 아니다. **없음 = 말하지 않는 로봇**(전과 같이 다룬다). ADR-018 #645 |
| `DispatchRequest.route`(10) | 관제가 허락한 경로의 노드 id 목록. 좌표는 싣지 않는다 — 좌표의 원천은 로봇이 켠 레이아웃 하나다. 주행하지 않는 태스크는 빈 목록 |
| `DispatchRequest.layout`(11) | 그 경로를 짠 레이아웃 `LayoutRef {map, hash}`. 없음 = 레이아웃을 이름 짓지 않는 관제 |
| `DispatchAck.reason` | `"layout_mismatch"` = 켠 레이아웃과 참조가 다름 · 경로의 노드가 레이아웃에 없음 · 경로가 있는데 참조가 없음. `"no_handover"` = 이 부팅의 인계를 아직 받지 않음. `"drive_settings_refused"` = 마지막에 받은 주행 설정을 받을 수 없음(§4.9) |

**로봇의 켜기 · 보고**(로봇 서버 `servers/robot/src/layout_store.rs` · `fleet_link.rs`)

- 인계 · `sync` 의 알림마다 아직 들고 있지 않은 `current` · `next` 를 받으러 간다(`current` 먼저 · §3.3.1). 보관하는 것 = 켠 것 · `current` · `next` 뿐 — 알림에서 빠진 꾸러미는 버린다.
- **켜기 = 관제의 `current` 를 받아 두었고 로봇이 쥔 일이 없을 때.** 일은 태스크뿐 아니라 끝난 태스크의 핸드셰이크 · 문 통과가 아직 장치를 쥔 동안도 포함한다. 옛 레이아웃으로 받은 태스크를 쥔 채 돌아온 로봇은 새 `current` 를 받아 두기만 하고, 그 일이 없어진 뒤 켠다(ADR-087 D3 · #265). `next` 는 켜지 않는다.
- `layout_ready` 로 보고하는 것 = 일 때문에 아직 켜지 못한 `current`, 아니면 받아 둔 `next`.
- 디스패치 대조 — 참조가 켠 것과 다르면 · 경로 노드가 레이아웃에 없으면 · 경로가 있는데 참조가 없으면 `layout_mismatch` 로 거절한다. 설비 작업은 접점 노드의 도킹(진입 · 반대 링크)을 켠 레이아웃에서 읽으므로 레이아웃이 없거나 도킹을 그리지 않으면 거절한다. 경로도 설비도 없는 태스크는 참조만 본다.

**관제의 판단**(`servers/fleet/src/readiness.rs` · `layout_rollout.rs` · `runtime.rs`)

- **할당 가드** — `layout_active` 칸을 보고하는 로봇이 관제의 현재 레이아웃(`map` · `hash`)을 켜지 않았으면 할당에서 뺀다(새 미션 · 보류 미션 재개 모두). 인계의 `not_ready` 에 `layout_mismatch` 가 실린다.
- **받기 순서** — 예약 레이아웃이 현재와 다르면 그것을 쥐지 않은 연결 로봇에게 `next` 를 알린다. 한 번에 `fetches_at_once` 대 · 쉬는 로봇 먼저(같으면 id 순). 받아 두면 자리가 다음으로 넘어간다. 예약이 바뀌면 처음부터.
- **교체 대기**(ADR-039 Am.4 조건 ④) — 연결 로봇이 모두 예약을 쥐었거나 `take_limit_s` 가 지나면 교체를 허락한다. 교체 틱의 알림은 받기를 알린 것보다 높은 세대로 다시 나간다.
- **옵션** = `GET` / `PUT /config/layout-rollout` — `take_limit_s` 기본 120 (30 – 900) · `fetches_at_once` 기본 8 (1 – 32) · 관제가 저장하고 매 틱 읽는다.
- **알람** — 알린 레이아웃(켤 `current` · 받을 `next`)을 `take_limit_s` 동안 쥐지 못한 로봇에 `robot_layout_not_taken`(Warning · 로봇 알람). 맞추면 내려간다. 현재 레이아웃을 켜지 못한 동안은 위 할당 가드로 새 일을 받지 않는다.
- 거절이 이어지는 경우 — 로봇이 `layout_mismatch` 로 거절한 일은 기다렸다 다시 보내고, 10 s 넘게 거절이 이어지면 `fleet_dispatch_refused` 가 선다(인계 · 받기 중의 짧은 거절은 알람 없음).
- 짐이 실렸거나 실렸을 수 있는 일(상위 취소가 `PAYLOAD_ABOARD` · `PAYLOAD_MAY_BE_ABOARD` 로 거절되는 일)은 거절이 이어지면 **보류**한다(원인 `task_failed` · 보류 행 `refused_reason` = 로봇이 말한 까닭). 보류되면 `fleet_dispatch_refused` 대신 보류 알람이 서고, 사람이 `/missions/{id}/resume` · `/settle` · `/redirect` 로 끝내거나 이어 간다. 저절로 다시 보내지 않는다. 짐이 없는 일은 보류하지 않는다(상위 취소가 된다).

  | 거절 | 보류하는 때 |
  |---|---|
  | 도크에서 나오지 않음 — 까닭이 `dock_refusal` 의 `PAYLOAD_BETWEEN` · `LIFT_BETWEEN` 이거나, 끝났다고 말한 쪽이 로봇이 아닌 받기 · 놓기 바로 뒤 | 로봇이 고장 · 작업을 막는 알람으로 섰을 때 바로, 아니면 10 s. `stopped_in` 이 그 받기 · 놓기를 가리킨다. 놓기는 로봇이 도크를 나온 뒤에도 가리킨다 — 짐이 로봇에 실려 있으면 놓기가 되지 않은 것이라, 그 포트로 돌아가 다시 놓기 전에는 주문이 끝나지 않는다 |
  | 적재 센서와 어긋남 — `NOTHING_TO_HAND_OVER`(놓기인데 짐이 없음) · `ALREADY_CARRYING`(받기인데 짐이 있음) | 같은 까닭이 10 s 이어지고 센서가 지금 반대로 읽지 않을 때(값을 주지 않는 로봇도 보류한다). 짐의 자리 = 모름 |
  | 그 밖의 모든 까닭 | 60 s |

  한도는 시계가 아니라 **거절로** 넘는다: 한도에 닿으면 기다림이 남았어도 한 번 더 묻고, 그때도 거절하면 보류한다. 세지 않는 시간 = 일을 내주지 않았거나 정하고도 내보내지 못한 동안(길이 비지 않음 · 원장이 밀림) · 로봇이 일을 받을 수 없던 동안(무응답 · 비상정지 · 알람). 돌아와 같은 까닭으로 거절하면 이어서 세고 다른 까닭이면 새로 센다. 예외 = 도크에서 나오지 않는 까닭 셋(`DEVICE_MOVES` · `LIFT_BETWEEN` · `PAYLOAD_BETWEEN`)은 로봇이 그 거절로 스스로 선 동안도 센다. 그 정지는 로봇이 거절하며 올리는 알람(차례로 `PIO_HALTED_IN_DOCK` · `LIFT_HEIGHT_NOT_REACHED` · `TRANSFER_LOAD_MISMATCH`)으로 알아보고, 비상정지 알람(`ESTOP_REQUESTED` · `INTERLOCK_ESTOP_INPUT`)이 함께 서 있거나 로봇이 들리지 않는 동안은 세지 않는다. 까닭을 가리지 않고 이어 세는 것은 로봇이 줄곧 일을 받을 수 있던 동안뿐이다.

  관제는 이 까닭들을 글자 그대로 알아본다(`probe-fleet-interface` `dock_refusal`). 문구를 바꾸면 계약 변경이다.

  **보내지 못해 막힌 짐 실린 일** — 거절이 아니라 관제가 내보내지 못하는 일이다. 상위가 취소할 수 없는 일에는 언제나 사람이 끝낼 길이 있다.

  | 막힌 까닭 | 하는 일 |
  |---|---|
  | 기다려도 풀리지 않음 — PIO 모듈이 없음(`fleet_robot_pio_missing`) · 목적지까지 길 자체가 없음(`fleet_route_unavailable`) | 60 s 뒤 보류(원인 `task_failed` · 보류 행 `blocked_by` = 그 알람 코드). 다른 로봇 · 닫힌 문 때문에 기다리는 것과 로봇이 갈 수 없던 동안은 세지 않는다. 길을 다시 찾으면 새로 센다. 서면 그 일의 알람은 내려간다 |
  | 그 밖의 모든 것 — 비상정지 · 고장 · 무응답 · 위치 상실 · 수동 · 운영 해제 · 규약 본문 없음(`fleet_port_protocol_missing`) 등 | 시간으로 보류하지 않는다. 사람이 `POST /missions/{id}/hold` 로 보류한다(원인 `operator_cancel` · 그때 서 있던 알람이 있으면 `blocked_by`) |

  `POST /missions/{id}/hold` — 본문 없음 · 권한과 기록은 `/resume` 과 같다(원장 사건 `PayloadHeld` 에 누가 · 언제). 받는 조건 = 짐이 실렸을 수 있음 · 아직 보류 · 취소 처리 중이 아님 · 로봇이 그 일을 하고 있지 않음(나간 태스크가 없거나, 로봇이 들리지 않음). 콘솔의 단추(`can_hold`)는 이 조건이 3 s 이어지면 뜬다. 아니면 409 와 코드 `fleet.mission_already_held` · `fleet.mission_being_cancelled` · `fleet.mission_without_payload` · `fleet.mission_under_way`, 그런 임무가 없으면 404 `fleet.unknown_mission`. 일하는 로봇을 세우는 길이 아니다(그것은 비상정지다). 들리지 않던 로봇이 돌아오면 그 태스크를 멈추라고 다시 알리고, 그동안 끝낸 받기 · 놓기는 그대로 받아들인다. 돌아온 로봇이 그동안 놓기를 끝냈어도 주문은 완료가 아니라 실패(`operator_cancel`)로 끝나고, 짐의 자리는 목적지로 적힌다. 보류되면 로봇이 돌아와도 저절로 이어 가지 않고, 관제가 다시 켜져도 남는다.

  **짐이 어디 있는지 묻는 재개** — `/resume` 에 `payload` 를 「설비에 있음」으로 말했는데 멈췄거나 의심되는 단계가 놓기이고 로봇의 적재 센서가 지금 짐 있음으로 읽으면, 로봇이 도크 안에 있든 밖에 있든 409 `fleet.payload_read_aboard`. 짐이 정말 설비에 있으면 로봇을 도크에서 빼서 센서가 비었다고 읽게 하거나 `/settle` 로 끝낸다(`/settle` 은 센서를 보지 않는다). 들리지 않는 로봇은 끊기기 전에 마지막으로 읽은 값으로 보고, 칸으로 일하는 로봇은 그 놓기의 칸만 본다. 센서 값이 없는 로봇은 사람의 말을 따른다. 놓기가 의심되고 로봇이 들리지 않는데 자리를 말하지 않으면 409 `fleet.payload_not_confirmed_aboard`. 한 번도 나가지 않은 받기는 무엇 때문에 보류되었든 센서가 짐을 읽어도 끝난 것이 되지 않고, 멈춘 단계(`stopped_in` = `pick`)로 사람에게 묻는다. 그 받기를 「로봇에 있음」으로 끝내면 관제가 신원을 읽는 운반물 종류는 「읽지 못함」과 같이 보류되어 id 를 묻는다(ADR-115).

  짐을 실은 로봇이 일을 받지 못하는 채(수동 · 운영 해제 · 준비 안 됨) 다음 구간이 기다리면, 이동 정체 한도(기본 30 s) 뒤 `robot_drive_stalled`(Warning)가 선다. 실린 짐을 놓는 것으로 시작하는 주문은 아직 아무것도 나가지 않았어도 같다. 관제가 시킨 이동을 하는 로봇은 이 경우가 아니며, 막히면 다른 로봇과 같이 Danger 로 오른다. 수동 자체는 알람이 아니며, 로봇의 고장 · 작업을 막는 알람 · 무응답이 이미 말하는 정지는 두 번 말하지 않는다.
- **콘솔 프레임** — `RobotLive.intake` = 지금 새 일을 못 받는 이유(ADR-088 D2). `refused` 는 사유 낱말 목록이다. 먼저 로봇 상태 사유가 많아야 하나(`silent` · `settling` · `no_handover` · `initializing` · `not_automatic` · `emergency_stop` · `fault` · `alarm:<코드>` · `not_localized` = 로봇이 위치를 모른다고 알림 — 작업을 막는 알람이 있으면 그 사유가 먼저) 오고, 이어서 관제 판정(`contract_unsupported` · `layout_mismatch` · `clock_off` · `payload_mismatch`)이 온다. 비어 있으면 막는 것이 없다. 쥔 작업은 사유가 아니며(그 작업 때문에 알람 사유가 가려지지 않는다), 운영 투입 해제(`enabled`)는 자기 칸에 있다. `missing_capabilities` = 로스터에는 있는데 신고에 없는 부착물 능력(그 능력이 필요한 일만 제외). `not_judged` = 관제가 판정할 입력이 없는 항목(`contract` · `layout` · `clock` · `payload` · `capabilities`) — `refused` 에 없다고 맞음이 아니다. 계약 · 부착물 능력은 로봇의 신고가, 레이아웃은 관제가 든 레이아웃과 로봇이 알리는 레이아웃이, 시간은 프레임의 시각이, 짐은 읽히는 적재 센서가 있고 하는 일이 없어야 판정한다. 첫 판정 전에는 다섯 다. `contract_version` = 이번 부팅의 신고 계약 판 · `null` = 신고 없는 로봇(인계도 판정하지 않음). `intake` 자체의 `null` = 칸이 생기기 전의 되감기 프레임.
- **시계 문턱** = `GET` / `PUT /config/clock-tolerance`(관리자 이상이 바꾼다) — `warn_ms` 기본 1000 · `error_ms` 기본 5000(솔루션의 호스트 허용 오차와 같은 값 · 둘 다 100 – 3600000 · `warn_ms` ≤ `error_ms`). 관제가 저장하고 다음 틱부터 그 값으로 판정한다. 오류 문턱이 3 분 이어지면 `clock_off`(ADR-088 D3).

**섞인 버전**(ADR-087 D7 · ADR-086)

레이아웃 칸은 계약 판(`RobotAnnounce.contract_version`)이 아니라 **칸이 있느냐**로 가른다. 모르는 칸은 protobuf 규칙대로 무시된다.

| 조합 | 동작 |
|------|------|
| **옛 로봇 + 새 관제** — 상태에 `layout_active` · `layout_ready` 메시지가 없다 | 「레이아웃을 모르는 로봇」. 할당 가드가 레이아웃을 판정하지 않고(대조 없이 디스패치) · 받기 순서와 교체 대기에서 빠지며 · `robot_layout_not_taken` 도 서지 않는다. 인계를 받은 뒤 연결마다 한 번 관제 로그에 경고(「the robot reports no layout …」 · `servers/fleet/src/robot_handover.rs` `warn_no_layout`)를 남긴다. 디스패치의 `route` · `layout` 과 인계의 알림은 그대로 실리지만 그 로봇은 모르는 칸으로 무시한다 |
| 칸은 보고하지만 아무것도 없음(`LayoutSlot` 안에 `layout` 없음) | 「아직 아무것도 없는 로봇」 — 판정 대상이다. 관제의 현재와 다르므로 할당에서 빠지고 받기 대상이 된다 |
| **새 로봇 + 옛 관제** — 알림이 없거나 디스패치에 `layout` 이 없다 | 로봇에 켠 레이아웃이 없다. 경로가 있는 디스패치 = `layout_mismatch` 거절 · 설비 작업 = 도킹을 읽을 수 없어 거절 · 경로도 설비도 없는 태스크만 받는다(ADR-087 D7 · ADR-094 정정과 같다) |
| 꾸러미 리스너가 없는 관제(알림 `url` 빈 값) | 로봇은 받으러 가지 않는다. 이미 보관한 해시면 켠다 |

섞인 버전이 없어지면(첫 실현장 전) 「레이아웃을 모르는 로봇」 갈래를 걷는다(ADR-087 D7).

**인계의 섞인 버전**(ADR-088 D7)

인계는 계약 판이 아니라 **로봇이 출생 신고(`announce`)를 하느냐**로 가른다.

| 조합 | 동작 |
|------|------|
| **신고하지 않는 로봇 + 새 관제**(옛 로봇 · stub · VDA5050 매퍼) | 「인계 없는 로봇」. 관제는 인계를 보내지 않고 상태 프레임만으로 운영한다. 연결마다 한 번 관제 로그에 경고(「the robot does not announce itself: it runs without a handover」 · `servers/fleet/src/robot_handover.rs` `warn_unannounced`)를 남긴다. 신고가 있어야 판정하는 계약 판 · 부착물 능력은 판정하지 않고(`not_judged` 에 `contract` · `capabilities` · `contract_version = null`), 상태 프레임에 없는 칸(레이아웃 칸 · 로봇 시각)도 판정하지 않는다. `no_handover` 사유는 서지 않는다 |
| **신고하는 로봇 + 새 관제, 인계 전** | 신고를 받고 그 부팅의 인계가 닿기 전까지 `no_handover` 로 새 일에서 뺀다. 같은 부팅의 로봇이 인계를 받았다고 보고하지 않으면 관제는 5 s 마다 다시 보낸다(`RESEND_AFTER_MS`) |
| **신고하는 새 로봇 + 옛 관제**(인계를 보내지 않음) | 로봇은 그 부팅의 인계를 받기 전까지 **모든** 디스패치를 `DispatchAck.reason = "no_handover"` 로 거절한다(`servers/robot/src/fleet_link.rs` `job`). 주행이 없는 태스크도 거절한다 — 인계가 싣는 걸린 비상정지 · 설정 · 레이아웃을 모른 채 일하지 않는다 |

신고하지 않는 로봇의 갈래도 첫 실현장 전에 걷는다(ADR-088 D7).

### 4.8 conduit — 경로 창 · 흐름 상한 인터럽트 (ADR-103)

정본은 `conduit.proto` 다. 두 인터럽트 모두 **관제가 로봇의 답(`InterruptAck`)을 기다리지 않는다** — 로봇이 상태 프레임에 쥔 것을 메아리로 싣고, 관제는 그것이 모자라거나 낡았으면 최신 것을 다시 보낸다(MQTT 가 잃거나 겹쳐 보내도 해가 없다). 계약 판 = `RobotAnnounce.contract_version` · 상수 = `ports/probe-fleet-interface/src/handover.rs`.

| 종류 · 칸 | 뜻 |
|-----------|-----|
| `RELEASE = 5` · `InterruptRequest.released_until`(6) | `task_id` 의 경로를 그 번호 노드까지 더 가도록 허락한다. 계약 4(`ROUTE_WINDOW_CONTRACT`) 이상 |
| `SPEED_CAP = 6` · `InterruptRequest.speed_cap_mmps`(7 · `optional uint32`) | `task_id` 의 경로를 가는 동안 속도를 그 값 이하로 묶는다 — mm/s 정수 · **0 = 경로 위에서 정상 감속으로 섬 · 없음 = 상한을 풂**. 정지가 아니라 흐름 값이다: 작업 · 런 상태를 그대로 두고, 로봇은 상한과 자기 한계의 최솟값으로 달리며(더 빨라지지 않음), release 가 끝나는 자리에서는 그대로 선다. 계약 7(`SPEED_CAP_CONTRACT`) 이상 |
| `InterruptRequest.attempt`(4) · `revision`(5) | RELEASE · SPEED_CAP 공통 규칙 — 다른 시도의 것은 버리고, 개정 번호는 시도 안에서 1 부터 자라기만 한다. **두 종류는 번호를 따로 센다**. 쥔 개정보다 높지 않은 상한은 말없이 버린다 |
| `RobotState.released_until`(28) | RELEASE 메아리 — 쥔 허락의 끝 노드 번호 |
| `RobotState.speed_cap`(34) = `SpeedCapHeld {revision(1), optional speed_mmps(2)}` | SPEED_CAP 메아리 — 실행 중인 작업에 대해 마지막으로 받은 상한을 받은 그대로(묶였든 아니든). `speed_mmps` 없음 = 그 개정이 상한을 풂 · **메시지 없음 = 쥔 상한 없음 또는 말하지 않는 로봇**. 관제는 다시 시작한 뒤 이 개정에서 번호를 잇는다 |
| `LimitSourceKind.LIMIT_SOURCE_KIND_FLEET_TRAFFIC = 11` | 상한이 속도 축을 묶을 때의 주행 한계 출처(`drive_limits.speed_mps.source`) — 포트 `LimitSource::FleetTraffic` · 관제 DTO `fleet_traffic` |

**로봇 쪽 규칙**(계약 7 · 규약이 정하지 않은 자리를 안전한 쪽으로): 무선이 끊기거나 새 말이 오래 없어도 마지막 상한을 쥔다(만료로 풀지 않음) · 안정적으로 낼 수 없이 낮은 상한은 0 으로 읽고 선다 · 작업이 끝나거나 취소되거나 재부팅하면 버리고 새 작업은 상한 없이 시작한다(끝난 작업의 해제가 다음 작업의 상한보다 늦게 닿아도 그 상한은 풀지 않는다) · Pause 와는 따로 쥐고 최솟값으로 합친다 · 상한 0 으로 오래 섰다가 풀리면 일시정지 뒤처럼 출발 경고를 하고, 경고 중 상한 0 · release 끝으로 다시 서면 경고를 버리고 실제로 움직일 때 다시 판정한다(경고를 마치고 브레이크 해제를 기다리다 바퀴가 돌기 전에 다시 서도 같다 — 정지는 끝나지 않았다) · 상한 0 에서 서 있는 로봇은 제자리 회전도 시작하지 않는다(이미 도는 회전은 마친다) · 경로 위에서 갈 데 없이 서 있으면(상한 0 · release 끝) 브레이크를 체결한다. 상세 = [T8 설계](design_notes/TASK-134_T8_speed_cap.md) §4.3.

**관제의 불이행 판정** — 작업 중인 로봇이 보낸 상한을 3 s 넘게 쥐었다고 말하지 않거나, 최신 상한을 쥐었다고 말하면서 감속 시간(로봇이 알린 감속도 · 없으면 0.3 m/s² · 저크를 알리면 감속도가 서고 풀리는 시간과 그때의 가속도가 죽는 시간까지) + 1 s 뒤에도 상한 + 0.1 m/s 를 넘으면 Warning `traffic_speed_cap_unheeded`(값 `variant = over_speed` · `cap_mps` · `speed_mps` 는 속도 불이행만). 일시정지하지 않고 상한 없는 로봇으로 다룬다(쥔 상한을 바로 풀고 로봇이 풀림을 쥐었다고 말할 때까지 다시 보냄). 로봇이 새 신고를 하면 내려가고, 「말하지 않음」은 최신을 쥐었다고 말해도 내려간다. 판정은 새 상태 보고에서만 한다 — 같은 보고를 틱마다 다시 읽은 것은 세지 않고, 보고 사이가 3 s 이상 벌어지면 처음부터 다시 센다. 들리지 않는 동안은 세지 않는다.

**콘솔 프레임** — `RobotLive.speed_cap_mps`(m/s) = 로봇이 메아리로 말하는 상한. `0` = 상한으로 경로 위에 선 상태 · `null` = 쥔 상한 없음 · 말하지 않는 로봇 · 칸이 생기기 전의 되감기 프레임. 관제가 마지막에 보낸 값이 아니다.

**섞인 버전**

| 조합 | 동작 |
|------|------|
| 계약 6 이하 로봇 + 새 관제 | **상한을 받지 않는다** — 관제는 보내지 않고(지금처럼 base 끝에 섬), 보내더라도 로봇은 모르는 종류로 거절한다(`"unknown interrupt kind"`) |
| 계약 7 로봇 + 옛 관제(받는 범위 `2..=6`) | 계약 밖이라 일을 받지 않는다(`contract_unsupported`) |
| VDA5050 로봇 | 보내지 않는다(§4.5). 링크의 속도 제한만 엣지 `maximumSpeed` 로 나간다 |

### 4.9 conduit — 로봇 설정 (ADR-088 Amendment 2026-12-26 · TASK-272)

관제가 로봇 모델의 기준정보에서 로봇에 넘기는 값이다. 정본은 `conduit.proto` · 한계와 겹침 검사 = `ports/probe-fleet-interface/src/robot_settings.rs`(솔루션 · 관제 · 로봇이 같은 함수를 쓴다).

| 메시지 · 칸 | 뜻 |
|-------------|-----|
| `RobotSettings` 1 · 2 | 이탈 한도 · 주행(ADR-099). 모든 로봇에 보낸다 |
| `RobotSettings` 3 – 13 | 출발 경고 · 켤 때 · 충전 뒤 점검 · 도킹 · 포크 · 패널 · 배터리 온도 · 알람 · 장치가 달린 쪽 · 제동 · 정밀 접근. **`settings.model` 을 말한 로봇에만** 보낸다. 14 = 배터리 잔량 기준에 비워 둠 |
| 묶음 없음 · 묶음 안의 칸 없음 | 관제가 정하지 않음 = 로봇은 자기 파일의 값으로 돈다. 배터리 온도 넷과 도킹 둘은 함께만 보낸다 |
| `InitRobot.robot_settings_hash`(14) · `SyncRobot.hash` | 관제가 셈한 설정의 해시. 로봇은 `RobotState.robot_settings_hash`(23)에 **받은 그대로** 되말한다 = 「받아서 읽었다」. 비어 있으면(옛 관제) 로봇이 스스로 셈한다 |
| `fleet.proto` `RobotConfig.settings`(17) | 솔루션이 로봇 모델의 저장된 설정을 명단에 싣는 자리. 3 – 13 의 번호와 칸이 위와 같다. 명단의 해시에 들어가므로 저장하면 도는 관제에 다시 간다. 정하지 않은 모델은 싣지 않고, 해시도 전과 같다 |
| `RobotAnnounce.software_features` 의 `settings.model` | 이 로봇의 SW 는 3 – 13 을 듣고 보고한다 |
| `RobotSettingsReport`(토픽 `settings` · 보관) | `boot_id` · `hash`(어느 설정에 대한 답인지) · `in_force`(지금 도는 값 · 파일의 값 포함 · 없음 = 말하지 않음) · `refused[]` · `waiting[]`(서면 · 다시 켜면). 연결마다, 그리고 바뀔 때 |
| `SettingRefused {path, reason}` | `path` = `after_charge.contactor` · `alarms.<코드>.grade` · 묶음 이름. `reason` = `not_fitted` · `out_of_range` · `conflicts` · `stop_lowered` · `safety_bound` · `unknown_alarm` · `unsupported` |

- **거절은 묶음마다**다. 받을 수 없는 묶음만 빠지고 나머지와 인계는 받는다. 주행(2)도 한 묶음이되, **거절한 동안 로봇은 새 일을 받지 않는다**(`drive_settings_refused` · 하던 일은 앞서 받은 값으로 마침): 현장의 속도와 짐마다의 한계는 로봇의 파일에 없다. 알람은 코드 하나가 묶음 하나다.
- 관제가 명단을 받을 때도 같다: 틀린 묶음은 로봇에 보내지 않고 아래 알람에 함께 싣는다.
- **관제 알람**(둘 다 Caution · 일은 계속 줌) — `robot_settings_refused`(값 `path` · `reason` · 까닭이 여럿이면 `several` 이고 까닭은 `path` 의 괄호 안) · `robot_settings_unsupported`(값 `path`). 지금 설정에 대한 답에 거절이 없거나 로봇이 듣는 판으로 올라오면 내려간다.

| 조합 | 동작 |
|------|------|
| `settings.model` 을 말하지 않는 로봇 + 새 관제 | 1 · 2 만 남긴 설정과 그것의 해시를 보낸다. 모델에 3 – 13 이 있으면 `robot_settings_unsupported` |
| 새 로봇 + 옛 관제 | 새 칸이 오지 않음 = 파일의 값. 해시는 로봇이 셈하고, 새 칸이 없는 설정의 글자는 전과 같다 |
| VDA5050 로봇 | 자리가 없다. 해시를 말하지 않으므로 보내지 않고 알람도 없다 |

**저장** — 솔루션 `GET · PUT /api/v1/robot-models/{id}/robot-settings`(읽기 = 로그인한 누구나 · 저장 = 관리자 이상 · 감사 기록 `robot_model.robot_settings`)

| 것 | 규칙 |
|----|------|
| 본문 | `{ "settings": { … } }`. **통째로 바꾼다**: 없는 값은 「정하지 않음」이다. `settings` 를 빠뜨린 본문은 422 |
| 응답 | `settings` · `limits[]`(`path` · `min` · `max`) · `defaults`(파일에도 없을 때 로봇이 쓰는 값 · 설정과 같은 모양) · `updated_at`. 단위는 칸 이름의 끝(ms · µm · µrad …). `defaults` 에 없는 값 = 파일이 반드시 가진 값(포크의 대기와 여유) 또는 없으면 판정하지 않는 값(도킹) |
| 동시 편집 | `If-Match` 가 다르면 412. **버전은 로봇 모델의 것과 하나다**: 모델을 저장하면 설정의 ETag 도 바뀌고, 그 반대도 같다(출발 각도와 이탈 한도가 서로 묶여 있음) |
| 틀린 값 | 422 `robot_model.settings_refused` + `refused[]`(아래의 이름표) — 모르는 키 · 다른 타입 · 범위 · 차례 · 한 쌍 · 로봇이 받지 않을 알람 설정을 **한 번에 모두** 말하고 아무것도 저장하지 않는다 |
| 알람 | 로봇과 같은 규칙(`fleet_alarms::refused`)으로 판정한다. 고를 수 있는 것은 `GET /robot-alarm-catalog` 가 말한다: 알람마다 `held`(묶인 까닭 `safety_bound` · `stop` · `pause` · `ends_charge` · `link_lost` · 없음 = 자유)와 `choices[]`(고를 수 있는 등급마다 함께 정할 수 있는 값). 은퇴한 코드는 싣지 않는다. 기준은 서버가 빌드될 때의 카탈로그이고, 최종 판정은 로봇이다 |
| 로봇 모델의 저장(`PUT /robot-models/{id}`) | 설정을 건드리지 않는다. 방향 이탈 한도를 저장된 출발 각도 이하로 좁히면 422 `robot_model.heading_deviation_within_departure`(값 `depart` · `least`, 도) |

**로봇이 어떻게 받았나** — 관제 `GET /robots/{id}/settings`(로그인한 누구나)

| 칸 | 뜻 |
|----|-----|
| `sent` | 관제가 이 로봇에 넘기는 모델의 설정(이탈 한도와 주행은 뺌). 설정을 받지 않는 로봇에는 `{}`. 관제가 명단을 아직 받지 못했으면 `null` |
| `in_force` | 로봇이 지금 쓰는 값(파일의 값 포함). **`sent` 에 대한 답이 아직 없으면 `null`** |
| `refused[]` | 로봇이 거절한 것과 관제가 명단에서 뺀 것 |
| `waiting[]` | 받았으나 아직 쓰지 않는 것 · `until` = `standing`(일 없이 서면) · `next_start`(다시 켜면) |
| `takes_settings` | `false` = 옛 로봇 · VDA5050 로봇. 아직 신고한 적이 없으면 `null` |

- 끊긴 로봇은 마지막에 말한 대로 답한다. 그 사이 설정이 바뀌면 새 `sent` 와 `in_force: null` 이다.
- **이름표**: `refused[]` 와 `waiting[]` 의 `path` 는 openapi 의 닫힌 목록 `SettingPath` 다(두 서버가 같음). 알람은 코드를 떼어 `path = alarms.codes.grade` · `code = MOTOR_STALL` 로 싣는다. `reason` 도 닫힌 목록 `SettingRefusalReason` 이다. 이 서버가 모르는 이름이나 까닭은 `unknown` 이고, 원래 글자는 `name` 에 있다.

### 4.10 초기 위치 보내기 (ADR-011)

사람이 콘솔에서 찍은 자리를 관제가 로봇에 전한다. **받을지는 로봇이 정한다.** 「받음」은 자리를 찾았다는 뜻이 아니다: 찾았는지는 `localized` 가 말한다. 콘솔 쪽 = §5.3.6 · 정한 까닭 = [S0 계약](design_notes/TASK-268_271_S0_contract.md) §1.

| | conduit | VDA5050 |
|---|---|---|
| 보냄 | `InterruptKind::SET_POSE = 8` · `pose_x_m`(10) · `pose_y_m`(11) · `pose_theta_rad`(12) · `pose_map`(13) | `initializePosition` 의 `x` · `y` · `theta`(-π – π) · `mapId` · `lastNodeId`. `lastNodeId` = 찍은 자리가 도착 반경 안에 드는 노드(여럿이면 가까운 것) · 없으면 빈 글 |
| 다시 보냄 | 안 함(QoS 1) | 로봇이 즉시 동작 목록에 올릴 때까지 2 초마다 같은 `actionId` 로, 10 초까지(QoS 0) |
| 받음 | `InterruptAck.accepted` | 동작 상태 `FINISHED` |
| 거절 | `reason` = 코드 · `pose_off_mm`(4) · `pose_off_mrad`(5) | `FAILED`. 까닭 = `errorReferences` 의 `actionId` 가 이 동작인 오류의 `errorDescription`(없으면 `errorType`). 코드는 없다 |
| 진행 중 | 없음 | 목록에 올랐고 끝나지 않은 동안 |
| 지원하지 않음 | 물어봐야 안다. 다섯 코드가 아닌 까닭으로 거절하면 이 명령을 모르는 옛 로봇이다(`pose_not_supported` + 로봇의 글) | factsheet 의 `INSTANT` 동작에 없음. factsheet 가 아직 없을 때도 같다. 보내지 않는다 |

거절 코드 = `pose_too_far` · `pose_other_map` · `pose_while_driving` · `pose_not_supported` · `pose_invalid`.

- 로봇마다 진행 중인 요청은 하나다. 새로 보내면 앞의 것은 다시 보내지 않고 그 답도 버린다.
- `localized = false` 인 동안의 자리로는 노드를 잡거나 놓지 않는다(ADR-103 D11). 우리 로봇은 받은 자리를 곧바로 상태에 싣는다.
- 관제를 다시 켜면 진행 중이던 요청은 잊고 다시 보내지 않는다.

### 4.11 관제가 건 비상정지를 풀기 (ADR-088 D6)

정지 → **해제**(로봇이 비상정지를 내려놓고 선 채로 있음) → **전체 재개**(로봇이 저마다 안전할 때 움직임)의 차례다. 콘솔 쪽 = §5.3.7 · 정한 까닭 = [S0 계약](design_notes/TASK-268_271_S0_contract.md) §2.

| | conduit | VDA5050 |
|---|---|---|
| 정지 | `EMERGENCY_STOP`. 서지 않았다고 말하는 동안 1 초마다 다시 보낸다 | `startPause` |
| 해제 | `RELEASE_STOP = 9`. 답이 없으면 2 초마다, 거절하면 10 초마다 다시 묻는다. 관제는 답을 기다리느라 서 있지 않으므로 그사이의 새 정지가 바로 나간다 | 보낼 것이 없다. 서지 않은 로봇에만 `startPause` |
| 해제의 거절 | `reason` = `estop_input` · `hw_protective` · `fault`. 다른 글이면 이 명령을 모르는 옛 로봇이다(`release_refused`) | — |
| 해제와 재개 사이 | `paused = true`. 로봇에서 풀려 `paused = false` 가 되면 `PAUSE` 를 보낸다(자동 모드일 때만). 그사이의 `InitRobot` 은 `paused = true` 를 싣는다 | 같음(`startPause`) |
| 재개 | `RESUME`. 보호 필드와 출발 경고는 로봇이 판정한다 | `stopPause`. 고장 · 비상정지가 없고 자동 모드일 때 보내고, 아니면 그것이 풀릴 때 보낸다. 보호 필드의 장애물(`fieldViolation`)은 미루는 까닭이 아니다: 움직이지 않는 것은 로봇의 책임이다 |
| 재개하지 않음 | 자동이 아님 · 다른 까닭으로 선 로봇 | 같음 + 누가 건 정지인지 모르는 로봇: 관제가 다시 켜졌거나 10 초 넘게 듣지 못한 사이에 서 있던 로봇(`VDA5050_PAUSED_AT_ROBOT`) |

- **재개는 교통의 판단을 거친다.** 교통이 세워 둔 로봇은 교통이 풀 때 간다.
- **나중의 정지가 이긴다.** 로봇에 보낼 것은 보내는 순간의 정지 기록에서 정하고 줄에 세워 두지 않는다. 해제나 재개가 가는 중이면 로봇이 이미 섰다고 말해도 새 정지를 보낸다.
- 해제를 받은 로봇이 3 초 뒤에도 비상정지라고 말하면 그것은 관제가 건 정지가 아니다. 다시 풀지 않는다.
- 저장된 정지를 읽기 전의 관제는 서 있는 로봇에 `paused = true` 로 인계하고, 상태를 아직 듣지 못한 로봇에는 인계를 미룬다.

---

## 5. REST API 계약 (클라이언트 ↔ 서버)

CRUD, 명령, 조회. HTTP/1.1 + JSON. Axum HTTP 핸들러.

### 5.1 공통 규칙

| 항목 | 규칙 |
|------|------|
| Base URL | `https://{host}:{port}/api/v1` |
| Content-Type | `application/json` |
| 인증 | `Authorization: Bearer <JWT>` |
| 페이지네이션 | `?page=0&page_size=20` (기본), 응답에 `total_count` 포함 |
| 정렬 | `?sort=field:asc` 또는 `?sort=field:desc` |
| 필터 | `?filter[field]=value` |
| 에러 응답 | HTTP 상태 코드 + `ErrorDetail` JSON body |
| 동시 수정 | Optimistic Locking (`If-Match` / `ETag` 헤더) |

**HTTP 상태 코드 매핑:**

| 코드 | 사용 |
|------|------|
| 200 | 조회/수정 성공 |
| 201 | 생성 성공 |
| 204 | 삭제 성공 |
| 400 | 잘못된 요청 (유효성 검사 실패) |
| 401 | 인증 실패 |
| 403 | 권한 부족 |
| 404 | 리소스 없음 |
| 409 | 충돌 (동시 수정, 중복, 상태 위반) |
| 422 | 비즈니스 규칙 위반 |
| 500 | 서버 내부 오류 |

### 5.2 솔루션 관리 서버 REST API

클라이언트의 **솔루션 관리 뷰**가 호출하는 엔드포인트.

#### 5.2.1 인증

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/auth/login` | 로그인 → JWT 발급 |
| POST | `/api/v1/auth/refresh` | Access Token 갱신 |
| POST | `/api/v1/auth/logout` | 로그아웃 (토큰 무효화) |

**갱신 실패의 두 갈래(콘솔 · #540)** — 콘솔은 갱신 응답을 둘로 가른다.
- 서버의 거절 = `401`(무효 · 만료 갱신 토큰) · `423`(잠긴 계정) → 세션을 끝내고 로그인 화면으로.
- 거절이 아닌 실패 = 연결 실패 · 시간 초과(갱신 요청 마감 30 s) · 페이지를 떠나며 끊김 · 서버나 프록시 오류(5xx 등) · 토큰 쌍이 아닌 답 → **세션을 유지**한다. 그 요청만 실패로 보이고 다음 요청이 다시 갱신한다. 서버가 돌아오면 갱신 토큰을 서버가 다시 검증하므로 약해지는 것은 없다. 관제실 상시 화면이 Solution 재시작에 로그인으로 떨어지지 않게 하는 규칙이다(`client/src/api/client.ts` `SessionHandlers`).

#### 5.2.2 사용자 관리

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/users` | 사용자 생성 |
| GET | `/api/v1/users` | 사용자 목록 조회 |
| GET | `/api/v1/users/{id}` | 사용자 상세 조회 |
| PUT | `/api/v1/users/{id}` | 사용자 수정 |
| DELETE | `/api/v1/users/{id}` | 사용자 논리 삭제 (BR-SOL-05) |

#### 5.2.3 레이아웃 관리

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/layouts` | 레이아웃 생성 |
| GET | `/api/v1/layouts` | 레이아웃 목록 |
| GET | `/api/v1/layouts/{id}` | 레이아웃 상세 |
| PUT | `/api/v1/layouts/{id}` | 레이아웃 수정 |
| DELETE | `/api/v1/layouts/{id}` | 레이아웃 삭제 |
| POST | `/api/v1/layouts/{id}/upload-cad` | CAD(DXF/DWG) 파일 업로드 |
| POST | `/api/v1/layouts/{id}/generate-world-pack` | World Pack(IR) 생성 (BR-SOL-07) |
| GET | `/api/v1/layouts/{id}/world-pack` | World Pack 다운로드 |

#### 5.2.4 로봇 모델 관리

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/robot-models` | 로봇 모델 생성 |
| GET | `/api/v1/robot-models` | 모델 목록 |
| GET | `/api/v1/robot-models/{id}` | 모델 상세 (Capability 포함) |
| PUT | `/api/v1/robot-models/{id}` | 모델 수정 |
| GET · PUT | `/api/v1/robot-models/{id}/robot-settings` | 모델이 로봇에 정하는 설정(§4.9) |
| GET | `/api/v1/robot-alarm-catalog` | 로봇 알람마다 기본값 · 고를 수 있는 등급과 값 · 묶인 까닭(§4.9) |
| DELETE | `/api/v1/robot-models/{id}` | 모델 삭제 |
| POST | `/api/v1/robot-models/{id}/instances` | 로봇 인스턴스 생성 |
| GET | `/api/v1/robot-models/{id}/instances` | 인스턴스 목록 |
| PUT | `/api/v1/robot-instances/{id}` | 인스턴스 수정 (Capability 오버라이드) |

#### 5.2.5 설비 관리

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/equipments` | 설비 생성 |
| GET | `/api/v1/equipments` | 설비 목록 |
| GET | `/api/v1/equipments/{id}` | 설비 상세 |
| PUT | `/api/v1/equipments/{id}` | 설비 수정 |
| DELETE | `/api/v1/equipments/{id}` | 설비 삭제 (참조 무결성 확인) |

#### 5.2.6 운반물 관리

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/payloads` | 운반물 타입 생성 |
| GET | `/api/v1/payloads` | 운반물 타입 목록 |
| PUT | `/api/v1/payloads/{id}` | 운반물 타입 수정 |
| POST | `/api/v1/payload-instances` | 운반물 개체 등록. `usage_count` = 지금까지 쓴 횟수. 자리는 받지 않는다 |
| PUT | `/api/v1/payload-instances/{id}` | 등록 정보 수정. 본문의 `usage_count` · `last_known_zone_id` · `last_robot_id` · `last_tracked_at` 은 받되 저장하지 않는다 |
| PUT | `/api/v1/payload-instances/{id}/tracking` | 자리 · 횟수 바로잡기. `{ "place": { "kind", "id", "solution_id" }, "seen_last_tracked_at", "usage_count", "seen_usage_count" }` — `place` 와 `usage_count` 중 하나는 있어야 하고, 각각 사람이 읽었던 값(`seen_*`)을 함께 보낸다. `seen_last_tracked_at` 은 읽은 글자 그대로, 없었으면 `null`. 그사이 관제의 줄이 그 값을 바꿨으면 409 `payload_instance.tracking_changed`(줄은 `updated_at` 을 바꾸지 않아 `If-Match` 로는 알 수 없다). 포트 · 노드는 `id` 와 `solution_id`, 로봇은 로봇 개체의 `id` 가 필요하다. 솔루션과 로봇은 있는 것이어야 하고, 포트 · 노드가 있는지는 보지 않는다(배치가 바뀔 수 있다). 횟수는 0 – 1,000,000,000. 어긋나면 422. 감사 기록을 남긴다 |

#### 5.2.7 작업지시서 관리

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/work-instructions` | 작업지시서 Pack 생성 |
| GET | `/api/v1/work-instructions` | 지시서 목록 |
| GET | `/api/v1/work-instructions/{id}` | 지시서 상세 (Steps 포함) |
| PUT | `/api/v1/work-instructions/{id}` | 지시서 수정 |
| POST | `/api/v1/work-instructions/{id}/approve` | 지시서 승인 (BR-SOL-08) |

#### 5.2.8 소프트웨어 관리

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/sw-packages` | 소프트웨어 업로드 + 검증 (BR-SOL-04) |
| GET | `/api/v1/sw-packages` | 패키지 목록 |
| GET | `/api/v1/sw-packages/{id}` | 패키지 상세 |
| DELETE | `/api/v1/sw-packages/{id}` | 패키지 삭제 |

#### 5.2.9 솔루션 라이프사이클

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/solutions` | 솔루션 생성 |
| GET | `/api/v1/solutions` | 솔루션 목록 |
| GET | `/api/v1/solutions/{id}` | 솔루션 상세 |
| PUT | `/api/v1/solutions/{id}` | 솔루션 구성 수정 |
| DELETE | `/api/v1/solutions/{id}` | 솔루션 삭제 (BR-SOL-01: Running 시 거부) |
| POST | `/api/v1/solutions/{id}/start` | 솔루션 시작 (body: profile) |
| POST | `/api/v1/solutions/{id}/stop` | 솔루션 정지 (body: mode) |
| GET | `/api/v1/solutions/{id}/status` | 솔루션 실행 상태 조회 |
| POST | `/api/v1/solutions/{id}/promote` | Promotion Gate 점검 + 승격 (BR-SOL-03) |

#### 5.2.10 OTA 배포

| Method | Path | 설명 |
|--------|------|------|
| GET | `/api/v1/agents` | 등록된 에이전트 목록 |
| GET | `/api/v1/agents/{id}` | 에이전트 상세 (헬스, SW 목록) |
| POST | `/api/v1/agents/deploy` | OTA 배포 실행 |
| GET | `/api/v1/agents/{id}/deploy-history` | 배포 이력 조회 |

#### 5.2.11 서버 설정

`GET /api/v1/settings` · `GET` / `PUT /api/v1/settings/{key}`(본문 `{ "value": … }`). 읽기 = 로그인한 누구나 · 바꾸기 = 관리자 이상 · 모양이나 범위가 틀리면 `422`. 바꾼 사람과 때는 `updated_by` · `updated_at` 에 남는다.

로그인 설정(`auth.*`)은 아무도 저장하지 않았어도 목록에 나온다: 값 = 그 서버의 환경 변수(없으면 기본값) · `updated_at` = `null`. 이 키들만 `range`(`min` · `max` · `default`)를 준다. **저장한 값이 환경 변수를 이기고**, 다음 로그인이나 갱신부터 쓰인다. 환경 변수는 범위 검사를 받지 않는다.

| 키 | 뜻 | 범위 · 기본 | 환경 변수 |
|---|---|---|---|
| `auth.max_failed_logins` | 잇따라 틀리면 계정을 잠그는 횟수(BR-SOL-06). 잠금은 끌 수 없다 | 3 – 20 번 · 5 | `AUTH_MAX_FAILED_LOGINS` |
| `auth.lock_duration_secs` | 잠긴 시간. 이미 잠긴 계정은 잠길 때의 시각에 풀린다 | 60 – 86400 초 · 900 | `AUTH_LOCK_DURATION_SECS` |
| `auth.access_ttl_secs` | 접속 토큰 수명. 역할 변경과 계정 삭제는 다음 갱신에 듣는다 | 300 – 3600 초 · 900 | `AUTH_ACCESS_TTL_SECS` |
| `auth.refresh_ttl_secs` | 갱신 토큰 수명 = 콘솔을 쓰지 않아도 로그인이 남는 시간. 하한 = 접속 토큰 상한의 두 배라 쓰는 중인 콘솔이 끊기지 않는다 | 7200 – 2592000 초(30 일) · 604800(7 일) | `AUTH_REFRESH_TTL_SECS` |

이미 나간 토큰은 받을 때의 수명을 지킨다. 그래서 줄여도 저장한 사람이 바로 끊기지 않고, 길게 나간 갱신 토큰도 그 자리에서 짧아지지 않는다.

### 5.3 관제 서버 REST API

클라이언트의 **관제 뷰 + 분석 뷰**가 호출하는 엔드포인트. 솔루션이 Running 상태일 때만 유효 (BR-CLI-01).

#### 5.3.1 관제 현황

| Method | Path | 설명 |
|--------|------|------|
| GET | `/api/v1/fleet/status` | Fleet 전체 상태 (로봇 요약, 임무 요약, KPI) |
| GET | `/api/v1/fleet/robots` | 로봇 목록 (위치, 상태, 배터리) |
| GET | `/api/v1/fleet/robots/{id}` | 로봇 상세 |

#### 5.3.2 Mission / Order

| Method | Path | 설명 |
|--------|------|------|
| POST | `/api/v1/fleet/missions` | Mission 제출 |
| GET | `/api/v1/fleet/missions` | Mission 목록 |
| GET | `/api/v1/fleet/missions/{id}` | Mission 상세 (Task DAG 포함) |
| POST | `/api/v1/fleet/missions/{id}/cancel` | Mission 취소 |
| GET | `/api/v1/fleet/orders` | Order 목록 |
| GET | `/api/v1/fleet/orders/{id}` | Order 상세 |

주문 줄(`OrderLive` · 지금은 `/ws` 프레임의 `orders[]`)의 `cancel_refusal` = `{ reason, at_ms }` — 상위의 취소를 마지막으로 거절한 까닭(`payload_aboard` · `payload_may_be_aboard`)과 때(벽시계 · Unix ms). 거절한 적이 없으면 칸이 없고, 주문이 끝난 뒤에도 남는다(TASK-270 S1). `destination` 은 지금 가는 곳이고, 상위가 바꾼 적이 있으면 `destination_changed_from` 에 바로 앞의 곳이 온다(TASK-270 S2).

`given_again` = `{ times, reason, robot_id }` — 짐을 받기 전에 끊긴 일을 관제가 스스로 다시 맡겼을 때만 있다([ADR-116](adrs/ADR-116.md)). `times` = 다시 맡긴 횟수(두 번째 시도면 1) · `robot_id` = 마지막에 끊긴 로봇 · `reason` = 그 까닭(`emergency_stop` · `task_failed` · `circuit_breaker` · `restored_unclaimed` = 로봇이 일을 잊었거나 재시작 뒤 때맞춰 돌아오지 않았거나 명단에서 빠짐 · `dispatch_refused` = 로봇이 나머지를 계속 거절). 주문은 처리 중 그대로이고 상위에는 알리지 않는다. 끝난 지 오래되어 임무가 관제의 메모리에서 나간 주문에는 없다.

이 일에 쓰는 코드(모두 근원 = 주문 id):

| 코드 | 무엇 | 값 |
|---|---|---|
| `order_given_again` | 이력 한 줄(서지 않음 · Caution). 다시 맡길 때마다 | `order` · `times` · `robot` · `reason` |
| `order_keeps_breaking_off` | 서는 알람(Warning). 한 일이 세 번 이상 다시 맡겨짐 | `order` · `times` · `robot` · `reason` |
| `order_robot_absent` | 서는 알람(Warning). 지명한 로봇이 명단에도 없고 들리지도 않음 | `order` · `robot` |
| `order_failed` | 이력 한 줄(Warning). 되풀이의 한도로 끝났을 때만 값이 더해진다 | `order` + `times` · `robots`(쉼표) · `reason` |

#### 5.3.3 이벤트 / 분석

| Method | Path | 설명 |
|--------|------|------|
| GET | `/api/v1/fleet/events` | 이벤트 로그 조회 (시간 범위 필터) |
| GET | `/api/v1/fleet/kpi` | KPI 리포트 (Makespan, Utilization, Autonomy) |
| GET | `/api/v1/fleet/run-bundles` | Run Bundle 목록 |
| GET | `/api/v1/fleet/run-bundles/{id}` | Run Bundle 상세 |
| POST | `/api/v1/fleet/run-bundles/{id}/replay` | Replay 시작 |

#### 5.3.4 트래픽 / 자원

| Method | Path | 설명 |
|--------|------|------|
| GET | `/api/v1/fleet/traffic-incidents` | 교통 인시던트 목록 |
| GET | `/api/v1/fleet/resource-leases` | 자원 점유 목록 |
| GET | `/api/v1/fleet/energy-schedules` | 충전 스케줄 목록 |

#### 5.3.5 관제 설정

`GET` · `PUT /config/*`. 읽기 = 로그인한 누구나 · 바꾸기 = 관리자 이상. 저장이 먼저다: 관제 DB(`ledger.fleet_settings`)에 남기지 못하면(`500` `fleet.setting_not_saved` · 아직 못 닿으면 `503`) 바뀌지 않는다. 이중화의 대기가 넘겨받아도, 관제를 다시 켜도 저장한 값으로 돈다. 범위 밖은 `400`. 응답은 값마다 `min_` · `max_` · `default_` 를 함께 준다.

환경 변수가 있는 설정은 **저장한 값이 환경 변수를 이긴다.** 환경 변수는 저장한 값이 없을 때의 값이고 범위 검사를 받지 않는다(그래서 `GET` 의 지금 값은 범위 밖일 수 있다). 저장되는 것은 관리자가 고른 값뿐이라, 다른 칸을 저장해도 환경 변수의 값이 굳지 않는다.

| 경로 | 키 | 뜻 | 범위 · 기본 | 환경 변수 | 듣는 때 |
|---|---|---|---|---|---|
| `/config/retention` | `order_retention_days` | 끝난 주문을 원장에 두는 날수. 끝나지 않은 주문과 마지막 상태를 상위가 아직 받지 못한 주문은 지우지 않는다. 하한 7 일 = 주문을 지우면 그 외부 id 가 풀려, 오래 끊겼던 상위의 재전송을 새 주문으로 받게 된다 | 7 – 3650 일 · 90 | `FLEET_LEDGER_RETENTION_DAYS` | 상태 조회는 바로 · 삭제는 다음 청소(한 시간마다) |
| `/config/intake` | `max_live_orders` | 살아 있는 주문이 이만큼이면 새 주문을 거절(`QUEUE_OVERFLOW`). `null` = 로봇 수를 따름(두 배 · 최소 200). 낮춰도 받은 주문은 그대로 두고 새 접수만 막는다. 빼고 보내면 거절(`null` 도 고른 값이다). `applied_max_live_orders` = 지금 쓰는 수 | 10 – 5000 · `null` | `FLEET_MAX_LIVE_ORDERS` | 다음 틱 |
| `/config/network` | `off_graph_size_factor` | 길에서 벗어났다고 볼 거리 = 모델의 긴 변 × 이 값. 벗어난 로봇은 새 일을 받지 않는다. 상한 = 멀리 선 로봇을 길 위로 보면 가까운 노드까지 바닥을 가로지른다 | 0.5 – 3.0 배 · 1.5 | `FLEET_OFF_GRAPH_SIZE_FACTOR` | 다음 틱 |
| 〃 | `off_graph_tolerance_m` | 크기를 모르는 모델의 같은 거리 | 0.3 – 3.0 m · 1.0 | `FLEET_OFF_GRAPH_TOLERANCE_M` | 다음 틱 |
| 〃 | `world_swap_park_limit_m` | 레이아웃 교체 앞에 쉬는 로봇을 새 길로 옮길 최대 거리(지금 길의 길이) | 1 – 100 m · 10 | `FLEET_WORLD_SWAP_PARK_LIMIT_M` | 다음 틱 |
| `/config/comms` | `new_place_wait_secs` | 처음 보는 자리를 믿기까지 듣는 시간(ADR-103). 그동안 일을 받지 않는다 | 30 – 600 초 · 60 | `FLEET_NEW_PLACE_WAIT_S` | 로봇의 다음 보고 · 기다리는 중인 로봇도 |
| 〃 | `restart_claim_secs` | 다시 켜진 관제가 들리지 않는 로봇을 기다리는 시간(ADR-051) | 30 – 1800 초 · 120 | `FLEET_RECOVERY_CLAIM_S` | 다음 틱 · 도는 기다림도 |
| 〃 | `weak_wifi_dbm` | Wi-Fi 신호(RSSI)가 이보다 약하면 약전계로 본다(ADR-110 D4). `weak_after_secs` 넘게 이어지면 `robot_link_weak` 경고가 서고, 이 값보다 5 dB 넘게 세지면 내려간다. 알리기만 한다 — 로봇을 세우거나 늦추거나 돌리지 않는다 | -90 – -50 dBm · -75 | — | 로봇의 다음 보고 |
| 〃 | `weak_cellular_dbm` | 셀룰러 신호(RSRP)의 같은 기준 | -130 – -80 dBm · -110 | — | 로봇의 다음 보고 |
| 〃 | `weak_after_secs` | 약한 신호가 이만큼 이어지면 경고 | 3 – 300 초 · 10 | — | 로봇의 다음 보고 |
| 〃 | `link_drop_gap_secs` | 두 보고 사이가 이만큼 벌어지면 끊김 사건으로 기록(`ledger.link_drops`). `offline_after_secs` 보다 길면 저장 전체를 거절한다(`400` `fleet.link_drop_gap_over_offline` · 끊김 판정만 줄여 보내도 같다) | 2 – 300 초 · 3 | — | 로봇의 다음 보고 |

`/config/network` 와 `/config/comms` 의 위 칸, `/config/retention` 의 `order_retention_days` 는 빼고 보내면 그대로다.

#### 5.3.6 초기 위치 보내기

`POST /robots/{id}/pose` · 본문 `{ x, y, theta }`(m · rad · 지금 켠 배치의 지도) · 로그인한 누구나(회로 차단 해제와 같음). 답은 바로 `202 { request_id }` 이고, 로봇의 답은 프레임(§6.3.1 `pose_request`)으로 온다.

| 답 | 언제 |
|---|---|
| `400` | 세 값 가운데 빠진 것이 있거나 수가 아님 |
| `404` `fleet.unknown_robot` | 없는 로봇 |
| `409`(코드 없음) | 켠 배치가 없어 지도를 정할 수 없음 |

보낼 수 없는 로봇(`pose_blocked`)에도 `202` 로 답하고 보내지 않는다. 요청은 바로 끝난다: 지원하지 않음 = `refused` + `pose_not_supported` · 연결 끊김 = `no_answer`.

운영 이력(`/timeline/list` 의 줄 · `category` = `Robot`):

| `kind` | `params` |
|---|---|
| `RobotPoseSent` | `request_id` · `by` · `role` · `x` · `y`(m) · `theta`(rad) |
| `RobotPoseAnswered` | `request_id` · `state`(`taken` · `refused` · `no_answer`) · `refusal` · `off_mm` · `off_mrad`. 로봇이 적은 글은 `detail` |

새 요청이 대신한 요청과 관제를 다시 켜 잊은 요청에는 `RobotPoseAnswered` 가 없다.

#### 5.3.7 비상정지 · 해제 · 전체 재개

| 요청 | 역할 | 하는 일 |
|---|---|---|
| `POST /robots/{id}/estop` | 로그인한 누구나(회로 차단 해제와 같음) | 그 로봇만 세운다. `200 { stop_id }`. 이미 걸린 정지가 있으면 그 `stop_id` 이고, 다른 사람이 눌렀으면 이력에 `EstopEngaged` 가 같은 `stop_id` 로 한 줄 더 남는다. 연결이 끊긴 로봇은 돌아오는 대로 선다 |
| `POST /estop/release` · 본문 `{ stop_id }` | 관리자 | 그 정지를, `stop_id` 가 없거나 본문이 비면 걸린 정지를 모두 푼다. `200`. 아무도 움직이지 않는다 |
| `POST /estop/resume` | 관리자 | 푼 정지의 로봇을 모두 재개한다. `200`. 자기 정지가 아직 걸린 로봇만 빼고, 그 로봇이 다른 로봇의 재개를 막지 않는다 |

| 답 | 언제 |
|---|---|
| `400` | `stop_id` 를 읽을 수 없음 |
| `404` `fleet.unknown_robot` | 없는 로봇 |
| `409` `fleet.no_estop_latched` | 풀 정지가 없거나, 그 `stop_id` 는 걸려 있지 않음 |
| `409` `fleet.estop_not_released` | 재개: 전체의 정지가 걸려 있음 · 한 대의 정지뿐이고 푼 것이 없음 |
| `409` `fleet.no_estop_released` | 재개: 푼 정지가 없음 |
| `503` `fleet.estop_unread` | 해제 · 재개: 저장된 정지를 아직 읽지 못함 |

솔루션의 즉시 정지는 `ShutdownFleetRequest.requested_by`(`sub` · `role`)로 누른 사람을 싣는다. 비어 있으면 주체는 `unknown` 이다.

운영 이력(`category` = `Alarm`):

| `kind` | `params` |
|---|---|
| `EstopEngaged`(등급 `Emergency`) | `stop_id` · `scope` · `cause` · `actor` · `by` · `role` |
| `EstopReleased`(정지 한 건마다) | `stop_id` · `scope` · `by` · `role` |
| `EstopResumed` | `by` · `role` |

기록 = `ledger.estop_latch` 의 정지 한 건마다 한 줄(누가 걸고 · 풀고 · 재개했는가 · 재개한 뒤 아직 움직일 수 있게 되지 않은 로봇). 관제를 다시 켜거나 대기 서버가 넘겨받으면 여기서 같은 단계로 잇는다. 전체의 정지는 세운 로봇의 목록도 가지므로, 로봇이 등록되기 전에 재개해도 뒤에 등록되는 로봇에게 해제와 재개가 간다. 판 26 보다 낮은 관제는 여러 정지를 옳게 읽지 못해 이 원장을 넘겨받지 않는다(`min_reader`).

#### 5.3.8 운영 이력 · 주문과 임무의 끝

`/timeline/list` 의 줄 · 되감기 표식 · 프레임의 `events` 가 같은 칸을 싣는다. `detail` 은 영문 한 줄 그대로이고, 끝난 까닭은 `end_reason` 에 코드로 싣는다. 까닭이 없으면 칸을 생략한다.

| `kind` | `end_reason` |
|---|---|
| `OrderFailed` · `MissionFailed` | 끝난 까닭(`task_failed` · `restored_unclaimed` · `deadline_exceeded` …) |
| `OrderCancelled` | 취소한 까닭(`upstream_cancel` · `operator_cancel` · `solution_stop` · `world_swap` …). `detail` 은 `BeforeStart` · `InFlight` |
| `OrderCompleted` · `MissionCompleted` | 사람이 목적지로 옮겨 정리했으면 `settled_by_person` · 보통의 완료에는 없음 |

코드는 `GET /orders/endings` 의 `end_reason`(주문 원장)과 같다. 관제의 까닭이라 상위가 듣는 `END_REASON_*` 보다 둘이 더 있다: `held_by_person`(사람이 예외 대기로 옮긴 뒤 끝남 · 상위에는 `END_REASON_OPERATOR_CANCEL`)과 `payload_unread`(운반물 ID 를 읽지 못해 보류된 채 끝남 · 상위에는 까닭 없음). 이 둘을 두기 전에 끝난 주문의 원장에는 상위가 들은 것이 그대로 있다(앞은 `operator_cancel` · 뒤는 비어 있음). `held_by_person` 은 `GET /missions/held` 의 `cause` 로도 나온다. 사람이 목적지가 아닌 곳으로 정리한 끝의 코드는 보류한 까닭이고, 사람이 정리했다는 말은 `detail` 에만 있다. 없는 경우 = 접수 처리 중의 실패(`detail` 만) · 거절(`OrderRejected` 의 `detail` 이 까닭의 이름) · 이 칸이 생기기 전에 적힌 줄.

#### 5.3.9 신호 지도 (ADR-110 D5)

로봇이 보고한 무선 신호와 보고가 끊긴 자리를 2 m 칸으로 모은 지도. 읽기 = 로그인한 누구나 · 관제의 판정(교통 · 할당 · 속도)은 이 값을 읽지 않는다. 정본 = `servers/fleet/openapi.json`.

| 경로 | 답 |
|---|---|
| `GET /signal/cells` | 칸마다의 값과 등급 — 나쁜 칸부터 · 최대 20,000 칸(`total_cells` 가 더 크면 좋은 칸이 빠진 것) |
| `GET /signal/zones` | 맞닿은 `dead` 칸을 묶은 음영 구역 — 끊김이 많은 것부터 · 최대 200(`total_zones`) |
| `GET /signal/drops` | 끊김 하나하나 — 새것부터 · `limit` 1 – 2000(기본 500) · 더 있으면 `more` |

- **거르기** = `days`(오늘까지의 날수 · UTC 날 · 기본 7 · 1 – 보존 날수) · `medium`(`wifi` · `cellular` · `unknown` · 빼면 전부 — 매체마다 줄이 따로 온다). `window` 의 `observed_since_ms` · `last_ms` 도 거른 것의 시각이고(없으면 `null`), 구역의 `drops_per_hour` 는 거르든 안 거르든 그 구역의 매체가 기간 안에 처음 들린 때부터 나눈다. 읽지 못하는 값은 `400`. 원장에 아직 못 닿으면 `503` `fleet.ledger_not_reached`. 켠 배치가 없으면 `200` 에 빈 목록과 `map_id: null`.
- **켠 배치의 지도(`window.map_id`)에서 모은 것만 답한다.** 칸은 지도의 좌표라, 같은 지도 위에서 배치를 고쳐도 값은 이어진다. 다른 지도의 배치로 바꾸면 그 지도의 것만 나오고, 되돌리면 앞의 것이 다시 나온다.
- **등급** = 하위 10 % 신호(`low_dbm`)를 `/config/comms` 의 약전계 문턱(`weak_wifi_dbm` · `weak_cellular_dbm`)에 댄 것: 문턱 이상 `good` · 아래 `weak` · 5 dB 넘게 아래 `bad` · 15 dB 넘게 아래 `dead`. 신호와 상관없이, 끊김이 세 번 이상이고 그 칸에서 보낸 시간의 10 % 이상을 끊겨 있었으면 `dead`. 신호를 말한 로봇이 없으면 `unknown` 이고, 로봇이 간 적이 없는 칸은 목록에 없다 — 둘 다 「약함」이 아니다.
- **늦음** — 모은 것은 10 분마다 더해지고(`window.every_secs`), 같은 물음은 1 분 동안 같은 답을 준다. 관제가 갑자기 죽거나 넘어가면 아직 더하지 못한 것(최대 10 분)은 잃는다.
- 새 음영 구역이 생기면 운영 이력에 사건 한 줄이 선다(`signal_dead_zone_found` · 인자 `medium` · `x` · `y` · `area_m2` · 알람이 아니다).
- 표 = `ledger.signal_cells`(지도 · 칸 크기 · UTC 날 · 매체 · 칸마다 한 줄) · `ledger.link_drops`. 둘 다 90 일 뒤에 지운다. 주기 · 칸 크기 · 보존은 호스트의 환경 변수다(`FLEET_SIGNAL_MAP_MINUTES` · `FLEET_SIGNAL_CELL_M` · `FLEET_SIGNAL_RETENTION_DAYS` · `deploy/README.md`).

---

## 6. WebSocket 계약 (클라이언트 ↔ 서버)

실시간 스트림. JSON 인코딩. 향후 Protobuf 전환 가능.

### 6.1 연결

| 항목 | 값 |
|------|-----|
| 엔드포인트 | 목표 `wss://{host}:{port}/ws/v1` — **현 구현은 `ws://{host}:8081/ws`**(관제 서버, ADR-025) |
| 인증 | 핸드셰이크 서브프로토콜 (ADR-029): 클라가 `['probe.fleet.v1', 'bearer.<access_jwt>']` 제시 → 서버가 `probe.fleet.v1` 을 **에코**. `Authorization` 헤더는 브라우저 `WebSocket` 이 실을 수 없으므로 쓰지 않는다 |
| 인증 실패 | 업그레이드 **전** `401` (사유 구분 없음 — 서버 로그에만 남긴다). `token_type=access` 만 통과 |
| 토큰 만료 | 서버가 `exp` 도달 시 close code **4401** 로 종료 → 클라는 재발급 후 재연결(그 외 종료는 같은 토큰으로 재접속) |
| 하트비트 | WebSocket ping/pong (30초 간격) |
| 재연결 | 클라이언트 책임 (현 구현 2초 고정, Exponential Backoff 권장) |

### 6.2 메시지 프레임 구조

모든 WebSocket 메시지는 다음 JSON 구조를 따른다:

```json
{
  "type": "subscribe | unsubscribe | data | error",
  "channel": "채널명",
  "payload": { ... },
  "request_id": "UUID (선택, 요청-응답 매칭용)"
}
```

### 6.3 채널 정의

#### 6.3.1 관제 서버 WebSocket 채널

> **구현 현황(ADR-025 → #109)**: 아래 표는 **목표 채널 분해**다. 실제 구현은
> 단일 엔드포인트 `GET /ws` 가 틱마다 **`FleetUpdate` 프레임 하나**를 브로드캐스트
> 하는 형태이며(구독 봉투 없음), 그 안에 `robots[]`(위치 + 로스터 상태 + 배터리
> + serial) · `events[]`(평탄화된 도메인 이벤트) · `missions[]`(진행 중 임무)이
> 함께 실린다. 계약 SSOT = `servers/fleet/openapi.json`(utoipa 내보내기) →
> `npm run gen:api:fleet`, 드리프트는 CI 가드가 잡는다. 채널별 구독/해지는
> 소비자가 여럿이 될 때 도입한다(현재 소비자는 관제 뷰 하나).

| 채널 | 방향 | 빈도 | 설명 |
|------|------|------|------|
| `fleet.robots.positions` | 서버→클라이언트 | 높음 (초당 3~10) | 전체 로봇 위치 배치 업데이트 |
| `fleet.robots.{robotId}.state` | 서버→클라이언트 | 중간 | 특정 로봇 상세 상태 |
| `fleet.events` | 서버→클라이언트 | 중간 | 실시간 이벤트 피드 (ProbeEvent) |
| `fleet.kpi` | 서버→클라이언트 | 낮음 (수초 간격) | KPI 라이브 스냅샷 |
| `fleet.missions.{missionId}` | 서버→클라이언트 | 중간 | Mission 진행 상태 |
| `fleet.traffic` | 서버→클라이언트 | 낮음 | 교통 인시던트 실시간 |
| `fleet.alerts` | 서버→클라이언트 | 낮음 | 경고/알림 |

**구독 예시:**

```json
{
  "type": "subscribe",
  "channel": "fleet.robots.positions",
  "request_id": "abc-123"
}
```

**데이터 예시 (`fleet.robots.positions`):**

```json
{
  "type": "data",
  "channel": "fleet.robots.positions",
  "payload": {
    "sim_time_ms": 1234567890,
    "robots": [
      {
        "robot_id": "a3f1b2c4-...",
        "serial_number": "SR-2024-001",
        "x": 12.34,
        "y": 56.78,
        "theta": 1.57,
        "localized": true,
        "velocity": 0.42,
        "mode": "Navigating",
        "health": "Nominal",
        "battery": 0.852,
        "current_task": null,
        "status": "Working"
      }
    ]
  }
}
```

> **계약 SSOT 는 `servers/fleet/openapi.json`(`RobotLive`)** 이다 — 위 예시는 그
> 스키마를 사람이 읽기 쉽게 옮긴 것이고, 드리프트는 서버 측 가드
> (`openapi::tests::committed_openapi_json_is_current`)와 클라 `gen:api:fleet`
> diff 가 잡는다. **표기 정정(#114)**: 종전 예시의 `map_id`·`driving`·
> `battery_soc` 는 구현에 없는 필드였다(실제는 `mode`·`health`·`battery`(0–1)·
> `status`·`current_task`).
>
> **`localized`(#114, 이월 A4-a)** — `x`/`y`/`theta` 가 현장 맵 위에서 해석
> 가능한지. `false` 면 로봇이 아직 측위하지 못한 상태이고 좌표는 자리표시자다
> (VDA5050 `agvPosition.localized` 를 그대로 나른다). 프로토콜상 좌표를 안 보낼
> 방법이 없어 대개 **원점**이 실려 오는데, 원점은 맵 위의 실재하는 자리다 —
> 그래서 이 플래그 없이는 "위치를 모른다"와 "(0,0) 에 있다"가 구분되지 않는다.
> 콘솔은 `false` 인 좌표를 그리지 않고 운영자가 지정한 시드 위치
> (`robot_instances.seed_pose`)로 대체한다.
>
> **`payload_aboard` · `load`(ADR-035 Am.2 · TASK-205)** — 두 칸은 같은 질문의
> 다른 저자다. `payload_aboard` = 관제가 주문 사이에 기억하는 짐(받기로 끝난 주문이
> 남겼거나 사람이 `POST /robots/{id}/payload` 로 정함 · 있으면 지정 주문만 받고
> 충전하러 가지 않음) · `load` = 로봇 적재 센서의 읽음(`null` = 센서 없음 → 관제는
> 기억만 쓴다). **어긋남은 이 두 칸을 비교해 정하지 않는다** — 관제가 일이 없는
> 로봇만 판정해 `robot_payload_mismatch` 알람(`params.variant` = `unexpected` ·
> `missing`)으로 세우고, 콘솔은 그 알람을 읽는다(일하는 로봇의 센서는 단계보다
> 앞서 읽는다). 되감기의 옛 프레임에는 두 칸이 없다.
>
> **`deck`(ADR-115 · TASK-219)** — 칸으로 일하는 로봇(`payload.slots` 를 알리고 알린 칸이
> 모델의 칸과 같음)의 칸마다의 짐. 줄마다 `slot` · `carrying`(관제의 판정 `present` ·
> `unknown` · `absent`) · `payload_aboard`(주문 사이의 기억) · `load`(그 칸의 센서) ·
> `payload_type` · `payload_id`. 다른 로봇에는 칸이 없고 위의 두 칸이 전부다. 알린 칸이
> 모델의 칸과 다르면 `robot_deck_mismatch` 알람(`params.robot_only` · `model_only`)이 서고
> 그 로봇은 칸 하나짜리로 다룬다. 어느 칸인지 아무도 말하지 않은 짐이 실려 있으면
> `payload_in_no_slot` = `true` 가 함께 온다(없으면 칸이 없음). 이때 비었다고 읽는 칸도
> 「없음」으로 판정하지 않는다. 사람이 칸 하나를 「있음」으로 답하면 그 짐이 그 칸의 것이 된다.
>
> **사람의 답에 칸(TASK-219 S4)** — `POST /robots/{id}/payload` 의 `slot`(선택)은 그 칸만
> 말한다. 다른 칸의 기억은 그대로이고, 그 칸을 쓰는 일이 진행 중이거나 보류일 때만 409 다.
> 로봇에 없는 칸이나 칸으로 일하지 않는 로봇 = 400 `fleet.unknown_slot`. 응답의 `aboard` 는
> 로봇 전체의 기억이라, 다른 칸에 짐이 있으면 빈 칸을 말해도 `true` 다. 칸을 말하지 않으면
> 로봇 전체의 답이다: `false` = 모든 칸이 빔 · `true` = 실려 있으나 어느 칸인지 모름.
> `GET /missions/held` 의 줄에도 `slot` 이 있다(칸이 하나인 로봇과 모르는 칸은 `null`).
> 사람의 조치 기록(`PayloadResumed` 등)의 본문에는 칸을 알 때만 `slot` 이 있다.
> 원장의 요약 줄(`ledger.robot_payload`)은 한 칸의 「비었음」을 사람의 확인으로 적지 않는다.
> 칸을 모르는 앞 버전의 관제가 로봇 전체가 비었다고 읽지 않게 하려는 것이다.
>
> **로봇이 서는 보류(TASK-219 S4)** — 짐이 로봇과 설비 사이에 걸렸거나 도크에서 나오지 못하거나
> 로봇이 멈췄으면(비상정지 · 차단기 · 고장 · 되풀이해 죽은 관제가 떼어 놓은, 짐이 실렸을 수 있는
> 일) 그 로봇에 실린 다른 일도 함께 보류하고 아무것도 내보내지 않는다. 걸린 짐은 그 칸의 센서가
> 「있음」을 읽어도 걸린 것으로 본다: 로봇의 뒤이은 말이나 사람의 답이 푼다. 받기나 놓기가 아직 진행
> 중이면(그 사이의 취소 · 기한) 다른 일은 보류하지 않고 기다리며, 끝난 모습으로 정한다. 멈춘 일에
> 실린 것이 없으면(받으러 가던 길의 비상정지) 실린 다른 일은 그 멈춤을 까닭으로 저마다 보류된다.
> 재개한 받기나 놓기는 그 로봇의 다른 일보다 먼저 나간다. 함께 보류된 일의 까닭(`cause`)은
> 비상정지면 `emergency_stop`, 아니면 `task_failed` 다. 함께 보류된 줄에는 `held_with`(보류할 때의
> 까닭이 된 임무 · 바뀌지 않음)가 있다. 지금 로봇을 세우고 있는 임무는 `kept_by` 로 따로 온다
> (없으면 `null` · `held_with` 와 다를 수 있음). `kept_by` 가 있는 동안의 재개와 다시 운반은
> 409 `fleet.robot_stands_for_another` 다. 정리(settle)는 막지 않는다. 처리한 뒤에는 저마다의 근거로 이어 간다: 칸의 센서가 「있음」을
> 읽으면 저절로, 아니면 사람의 재개로. 취소 · 기한 · 다른 짐 · 읽지 못함 · 사람의 보류는 그 짐만
> 세운다.
>
> **`pose_request` · `pose_blocked`(ADR-011)** — 사람이 이 로봇에 마지막으로 보낸 자리와
> 로봇의 답(§5.3.6). `state` = `sent`(답을 기다림) · `working`(로봇이 잡는 중 · VDA5050
> 만) · `taken` · `refused` · `no_answer`(보낸 때부터 10 초 · `working` 이면 60 초).
> `sent_ms` · `answered_ms` 는 관제의 벽시계이고, `answered_ms` 는 로봇이 답한 때라
> `no_answer` 에는 없다. `refusal` · `off_mm` · `off_mrad` · `robot_text` 는 거절의
> 까닭이다. 관제를 다시 켜면 없어진다. `pose_blocked` = 지금 보낼 수 없는 까닭 하나
> (`pose_not_supported` · `offline`) · `null` = 보낼 수 있음. 달리는 중인지는 로봇이
> 판정하므로 여기 없다.
>
> **`estop`(ADR-088 · 로봇이 아니라 프레임의 칸)** — 관제가 건 비상정지. `phase` =
> `none` · `engaged`(전체의 정지가 걸림 · 또는 한 대의 정지만 있음) · `released`(푼 정지가
> 재개를 기다림 · 전체 재개는 이 단계에서만 받는다) · `resuming`(저절로 갈 로봇이 아직 서
> 있음) · `stops` = 단계와 상관없이 걸린 정지(푼 것은 뺌) · `released_by` · `released_ms` ·
> `resumed_by` · `resumed_ms` = 마지막 해제와 재개 · `standing` = 푼 정지의 로봇 가운데
> 재개만으로는 가지 못하는 로봇과 까닭. 저장된 정지를 읽기 전에는 `estop` 이 `null` 이다.
>
> | `reason` | 뜻 |
> |---|---|
> | `not_automatic` · `paused_at_robot` · `estop_input` · `hw_protective` · `fault` | 로봇으로 가야 함 |
> | `release_refused` | 로봇으로 가야 함. 해제를 모르는 로봇 · 해제나 재개를 10 초 안에 따르지 않은 로봇 |
> | `field_occupied` · `traffic` | 저절로 감. `traffic` 에는 업데이트로 붙잡힌 로봇과 관제의 말이 가는 중인 로봇도 든다 |
> | `start_warning` | 저절로 감. 로봇이 출발 경고 중임을 상태로 말하지 않아 **지금은 나오지 않는다** |
> | `offline` | 다시 들리면 판정한다. 해제와 재개도 그때 마저 한다 |
>
> `resuming` 은 저절로 갈 로봇이 없으면 `none` 이 되고 `standing` 도 빈다. 다시 켜진
> 관제는 한 번도 듣지 못한 로봇을 30 초까지 기다린 뒤에 끝낸다.

#### 6.3.2 솔루션 관리 서버 WebSocket 채널

| 채널 | 방향 | 빈도 | 설명 |
|------|------|------|------|
| `solution.{solutionId}.status` | 서버→클라이언트 | 낮음 | 솔루션 상태 변경 |
| `agents.{agentId}.update` | 서버→클라이언트 | 낮음 | OTA 배포 진행 상태 |

#### 6.3.3 주행 뷰 WebSocket 채널 (양방향)

| 채널 | 방향 | 빈도 | 설명 |
|------|------|------|------|
| `robot.{robotId}.detail` | 서버→클라이언트 | 높음 | 센서 데이터, 내부 상태, 경로 |
| `robot.{robotId}.manual` | **클라이언트→서버** | 높음 | 수동 조작 명령 (조이스틱 입력) |

**수동 조작 메시지:**

```json
{
  "type": "data",
  "channel": "robot.a3f1b2c4-.../manual",
  "payload": {
    "vx": 0.5,
    "vy": 0.0,
    "omega": 0.1,
    "timestamp": "2026-04-02T10:30:00.000Z"
  }
}
```

### 6.4 Protobuf 전환 전략

현재 JSON 기본. 클라이언트 팬아웃 병목 측정 후 고빈도 채널만 선택적으로 Protobuf 전환 가능.

**전환 시 변경 범위:**
- 서버: WebSocket 핸들러에서 `serde_json` → `prost` 직렬화 교체
- 클라이언트: `ts-proto` 생성 디코더 추가, WebSocket `binaryType = "arraybuffer"` 설정
- 채널별 독립 전환 가능 (고빈도 채널만 Protobuf, 저빈도는 JSON 유지)

**전환 후보 (우선순위):**
1. `fleet.robots.positions` — 최고빈도, 팬아웃 영향 최대
2. `robot.{robotId}.detail` — 센서 데이터 고빈도
3. 나머지 — 측정 결과에 따라 판단

---

## 7. WASM 공유 API

클라이언트가 서버와 동일한 도메인 로직을 브라우저에서 실행하기 위한 WASM 인터페이스.

### 7.1 공유 대상 크레이트

| 크레이트 | WASM target | 클라이언트 용도 |
|---------|-------------|---------------|
| `probe-world` | `wasm32-unknown-unknown` | IR 파싱, 좌표 변환, Zone 질의, 충돌 검사 |
| `probe-event` | `wasm32-unknown-unknown` | ProbeEvent 타입 공유, KPI 계산/표시 |

**같은 판정 = 같은 시뮬레이션(ADR-112)** — 콘솔과 서버가 같은 검출 · 평가 코드를 쓰게 하려고 WASM 으로 공유한다 · 콘솔에서 같은 판정을 따로 구현하지 않는다 · 콘솔이 아직 부르지 않는 바인딩도 설계의 일부.

### 7.2 공개 함수 (wasm-bindgen)

정본은 코드다 — `core/probe-world/src/wasm.rs` · `core/probe-event/src/wasm.rs`(콘솔 쪽 타입 = `client/src/wasm/probe-world/probe_world.d.ts`). 콘솔이 지금 부르는 것과 바인딩만 있는 것의 구분은 [ui_spec.md](ui_spec.md) §6.1 이 든다.

### 7.3 WASM 빌드 제약

- I/O, 네트워크, 파일 시스템 의존 제거 필수
- `#[cfg(target_arch = "wasm32")]` 조건부 컴파일로 분리
- wasm-pack → npm 패키지로 빌드, React에서 import

---

## 8. 확장 포인트

현재 확정된 프로토콜 외에 향후 추가될 수 있는 통신 계약. RobotAdapter Trait이 프로토콜 확장의 경계이다.

### 8.1 ROS2 (DDS)

| 항목 | 계획 |
|------|------|
| 구현체 | `probe-adapter-ros2` (adapters/ 디렉토리) |
| 프로토콜 | DDS (ROS2 네이티브) |
| 인코딩 | CDR |
| 상태 | 미확정, Design Phase에서 필요성 확인 후 결정 |
| 영향 범위 | Adapter 추가만으로 기존 코드 변경 없음 |

### 8.2 Custom Protocol Adapter

| 항목 | 계획 |
|------|------|
| 구현체 | `probe-adapter-custom` (벤더별) |
| 프로토콜 | 벤더 정의 |
| 상태 | 미확정 |
| 영향 범위 | Adapter 추가만으로 기존 코드 변경 없음 |

---

## 9. 제약 사항

| 항목 | 값 | 비고 |
|------|-----|------|
| gRPC 최대 메시지 크기 | 4 MB (기본값), WorldPack 전송 시 streaming 사용 | tonic 설정 |
| REST 최대 요청 크기 | 50 MB (CAD 파일 업로드) | Axum 설정 |
| WebSocket 최대 프레임 크기 | 64 KB | JSON 메시지 기준 |
| MQTT 최대 페이로드 | 1 MB | 내장 브로커(§4.6) |
| REST 타임아웃 | 30초 (기본) | 파일 업로드 제외 |
| gRPC 타임아웃 | 10초 (기본), 30초 (InitFleet) | 서비스별 차등 |
| WebSocket 하트비트 | 30초 ping/pong | |
| VDA5050 state 최소 주기 | 30초 | VDA5050 스펙 |
| TLS | 운영 환경 필수 (모든 프로토콜) | NFR-SEC-002 |
| MQTT QoS | 0 (기본), 1 (connection 토픽만) | VDA5050 스펙 |

---

## 10. 가정 (Assumptions)

| ID | 가정 | 영향 |
|----|------|------|
| ASM-IC-001 | tonic-web 또는 Axum 내장 gRPC-Web 없이, 클라이언트는 REST+WebSocket만 사용한다 | 클라이언트 통신 전략 |
| ASM-IC-002 | .proto 파일에서 `ts-proto` 또는 동급 도구로 TypeScript 타입을 자동 생성할 수 있다 | 스키마 SSOT 전략 |
| ASM-IC-003 | rumqttd 내장 브로커가 300대 이하 로봇에서 충분한 성능을 제공한다 | MQTT 브로커 선택 |
| ASM-IC-004 | VDA5050 3.0 JSON 스키마가 Probe의 로봇 제어 요건을 충족한다 | VDA5050 채택 |
| ASM-IC-005 | WebSocket JSON 인코딩이 클라이언트 20대 이하 환경에서 병목이 되지 않는다 | WebSocket 인코딩 |

---

## 11. 미확정 사항 (Open Questions)

| ID | 항목 | 질문 | 상태 |
|----|------|------|------|
| OQ-IC-001 | WebSocket Protobuf 전환 기준 | 클라이언트 몇 대, 어느 대역폭에서 전환할지 측정 기준 | Open |
| OQ-IC-002 | REST API 버전 관리 | URL 경로 버전(`/v1/`) vs Accept 헤더 버전 | Open (현재 URL 경로 방식) |
| OQ-IC-003 | MQTT 브로커 HA | rumqttd 단일 인스턴스 → 이중화 필요 시 전략 | Open |
| OQ-IC-004 | gRPC reflection | 개발 편의를 위한 gRPC reflection 서비스 활성화 여부 | Open |
| OQ-IC-005 | WebSocket 인증 갱신 | 장기 연결에서 JWT 만료 시 재인증 절차 | Open |

---

## 12. 관련 근거 / 출처 (Evidence & Sources)

| ID | 근거 | 출처 문서 | 비고 |
|----|------|----------|------|
| SRC-IC-001 | VDA5050 3.0 토픽 구조, 메시지 스펙 | `imported_context/VDA5050_EN.md` | §4 |
| SRC-IC-002 | RobotAdapter Trait dispatch/interrupt 이원 구조 | ADR-001 | §4.5 매핑 |
| SRC-IC-003 | Capability 동적 HashSet | ADR-002 | §3.2 RobotConfig |
| SRC-IC-004 | gRPC (tonic) 서버 간 통신 확정 | `tech_stack.md` | §3 전체 |
| SRC-IC-005 | 기능 시나리오 (7 FUNC-*) | `functional_spec.md` | §5 REST API 도출 |
| SRC-IC-006 | 도메인 모델 컨텍스트 간 관계 | `domain_model.md` §4.1 | §1.1 프로토콜 맵 |
| SRC-IC-007 | MQTT 토픽 구조 결정 | 세션 #006 논의 → ADR-053 Amendment 1 · TASK-142 D9 | §4.1 |
| SRC-IC-008 | REST + WebSocket + .proto SSOT 전략 | 세션 #006 논의 (OQ-DM-003 해소) | §1.2, §5, §6 |
| SRC-IC-009 | Work Instruction Pack Fleet 중계 + 캐시 전략 (초안 · 구현 없음 — SRC-IC-011 이 받기 층으로 일반화) | 세션 #006 논의 | §3.3.1 「작업지시서 팩」 |
| SRC-IC-010 | Probe 확장 worldSync 토픽 (초안 · 만들지 않음) | 세션 #006 논의, `domain_model.md` §4.1 World→Robot OHS | §4.2 |
| SRC-IC-011 | 해시 주소 꾸러미 받기 · 레이아웃 알림 · 보고 · 디스패치 참조 · 섞인 버전 | ADR-087 · ADR-088 · ADR-094 · TASK-202 | §3.3.1 · §4.7 |
