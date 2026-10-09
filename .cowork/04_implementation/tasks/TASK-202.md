# TASK-202 — 관제 → 로봇 레이아웃 꾸러미 받기 (ADR-087)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#268) — S1 Done · S2 = TASK-203 S1 에서 끝남 · 다음 = S3**(#268 Master 순서: TASK-203 S2 앞 → **S3** → TASK-203 S2 뒤) · ADR-087 Accepted(#263 · Master 「모두 권고대로, 상한 시간은 관제 옵션 설정으로 변경 가능하도록」) |
| 담당 | Forge + Lux + Sage · 로봇 쪽 = Pulse |
| Milestone | MS-005 |
| Intent | INT-003 · INT-004 |
| 유래 | Pulse #262 요청(로봇 서버에 관제 링크 없음 · 디스패치는 노드 id 만) · Master #262 현장 사실(맵 다운로드 두 단계) |
| 관련 | ADR-087 · ADR-039 Am.4 · ADR-051 Am.2 · Am.3 · ADR-052 · ADR-081 · ADR-085 · ADR-086(섞인 버전) · ADR-027 · ADR-068 · TASK-200(로봇별 인증서) · `interface_contract.md` §3.3.1 |

## 조각

각 조각은 시험 먼저 · 이웃 경계 시험 · 변이 확인. 계약이 바뀌는 조각(S2)은 관제 · conduit 대역을 같은 커밋 범위에.

### S1. 레이아웃 꾸러미 (D1 · D2) — ✅ Done (#265)
- 결과: 형식 = `probe-world::layout_bundle`(관제 · 로봇 공용) — JSON `{format: "probe.layout.v1", map, frame: "cad", nodes, links}` · 노드 = id · x · y · theta · z? · constraints(정렬 · 중복 제거) · service_point · enabled(설계값) · 링크 = id · from · to · speed_limit? · cost? · enabled. 라벨 · 포즈별 map_id 는 뺐다. 정체성 `BundleRef` · 읽기 `LayoutBundle::from_bytes`(형식 판이 다르면 거절).
- 관제: 정체성은 `WorldDesign.layout`(설계값 자리 — 실시간 덮어쓰기 무관 · 교체 때 월드와 함께) · `FleetCore`/`FleetRuntime` `layout` · `reserved_layout` · `layout_bundle(hash)`(현재 · 예약에서 다시 만든다 — S3 이 쓴다) · `WorldStatus.{layout, reserved_layout}`(S4 · S5 가 읽는다).
- 지도 id: `InitFleet` = 팩 매니페스트 `layout_id`(관제가 그동안 버리던 값) · 부팅 월드 = `BOOT_WORLD_MAP = "boot"`.
- 관제가 설치한 월드에서 한 지도의 경로망을 **결정적으로 직렬화**한다: `format` · 지도 id(IR `layout_id` = 배경 `map_id`) · 좌표계 · 노드(id 순) · 링크(id 순). 구역 · 설비 · 포트 · 규약은 넣지 않는다.
- 정체성 `{kind: layout, map, hash = SHA-256(바이트)}` 를 월드 설치 · 예약 때 계산해 둔다(바이트는 보관하지 않고 요청 때 다시 만든다 — 같은 월드 → 같은 바이트를 시험으로 고정).
- 시험: 규약 · 설비만 다른 두 월드 = 같은 해시 · 노드 좌표 하나 다름 = 다른 해시 · 순서만 다른 입력 = 같은 바이트 · 해시 없는 개발용 부팅 월드에도 해시.

### S2. conduit 계약 (D3 · D5 · D7)
- **→ TASK-203 S1 이 흡수(#265 · ADR-088)** — 레이아웃 보고 · 알림 · 디스패치 참조는 출생 신고 · InitRobot · SyncRobot 과 같은 conduit 편집 하나로 한다. 레이아웃 알림의 전달은 InitRobot(`current` · `next`) · SyncRobot 범위 `layout` 이다. 아래는 그 편집이 담을 레이아웃 몫이다.
- `conduit.proto`: `RobotState` 11 = 레이아웃 보고 메시지(켠 것 · 받아 둔 것 — 각각 `{kind, map, hash}` · 메시지로 감싸 「칸 모름」과 「없음」 가름) · `DispatchRequest` 9 = 허락한 경로 노드 id 목록 · 10 = 레이아웃 참조 `{map, hash}` · 꾸러미 알림 메시지 `{current, next}` 각 `{kind, map, hash, size, url}`.
- 알림 전송: MQTT 는 로봇 tenant 의 retained 토픽(`/tenants/{robot}/conduit/…` · TASK-200 격리 안) · gRPC 형제는 서버 스트림. 디스패치 거절 사유 `layout_mismatch`.
- 관제 쪽 Rust: `TaskSpec` 의 경로 · 참조(지금 `parameters` 의 `route` 를 타입 있는 칸으로) · 어댑터가 보고한 레이아웃을 `RobotInput` 으로.
- 섞인 버전(D7): 상태에 칸이 없는 로봇 = 「레이아웃을 모르는 로봇」 — 대조 없이 디스패치 · 연결마다 경고 한 번 · 교체 받기 대기에서 뺌.
- **시도 번호**(리뷰 2026-10-09 001 R3 · Master #265 「권고대로」): `DispatchRequest` 에 시도 번호 · 로봇이 태스크 보고(시작 · 완료 · 실패)에 되돌려 준다 · 관제는 사람이 재개할 때마다 그 태스크의 번호를 올리고, 지난 번호의 보고를 버린다(재개 뒤 늦게 온 옛 `TaskFailed` 사본이 새 실행을 보류시키지 않게). 번호 칸이 없는 옛 로봇(0) = 지금처럼. 시험 = 리뷰의 재현 초안(재개 · 재디스패치 · 확인 뒤 옛 사본 → 보류 아님) + 새 실행의 실패는 수용.

### S3. 로봇용 HTTPS 리스너 (D6)
- **시작 재료 (#268 조사 · 다음 세션이 바로 쓴다)**
  - **왜 지금**: 관제는 디스패치마다 레이아웃 참조를 싣고(`fleet_core.rs` `spec.layout`) 경로는 노드 id 뿐이다. 로봇(`robot-serve` 의 `LayoutStore` · Pulse `e67576ff`)은 켠 레이아웃이 없으면 모든 경로를 `layout_mismatch` 로 거절한다 → 로봇이 받을 길(url)이 없으면 실제 로봇은 일을 하나도 못 한다.
  - **url 을 채울 자리**: 런타임 `send_inits` 가 `LayoutNotices::default()` 를 넘긴다(`runtime.rs` · `robot_handover::LayoutNotices{current, next, generation}`) — 여기서 `BundleNotice{kind: "layout", map, hash, size, url}` 를 만든다. 동기 구동기(`server.rs`)도 같은 자리. 재료 = `FleetCore::layout()` · `reserved_layout()`(`BundleRef` = map · hash) · 크기 = `layout_bundle(hash)` 의 `to_bytes().len()`(매번 만들지 말고 해시별로 캐시) · `generation` = 아직 셀 자리가 없다(S4 `SyncRobot` 과 함께 · 선례 `overrides_generation`).
  - **mTLS 재료**: 브로커와 같은 재료 = `probe_tls::ENV_CERT` · `ENV_KEY` · `ENV_CLIENT_CA`(`bin/serve.rs` `broker_tls` · `server_transport_from_paths`) → `probe_tls::rustls_server_config`(`client_ca_pem` 이 있으면 클라이언트 인증서 필수) → `probe_tls::TlsListener::from_listener`. 콘솔 JWT 리스너(`ws_router`)와 섞지 않는다.
  - **로봇 확인**: 인증서 Organization = 로봇 tenant(`probe_tls::robot_tenant(robot_id)` = 하이픈 없는 소문자 UUID). 피어 인증서에서 Organization 을 읽는 런타임 도우미는 아직 없다(`issue.rs` 의 `organization` 은 시험용) → `x509-parser`(워크스페이스 의존성 · `probe-tls` 가 이미 씀)로 `probe-tls` 에 하나 둔다. 리스너가 피어 인증서를 요청에 넘기는 길(`PeerAddr` 처럼 `ConnectInfo`)도 함께.
  - **대기 관제**: 활성만 답한다(ADR-081) — 대기 관제가 리스너를 아예 열지 않을지, 열고 503 일지 정한다(브로커 · 증인 선례를 먼저 본다).
  - **시험 재료**: `probe_tls::issue::{new_ca, new_leaf, new_robot_leaf}` 로 CA · 서버 · 로봇 인증서를 만든다(다른 CA = 거절 시험). 로봇 쪽 받기 · 해시 검증 = Pulse(`LayoutStore::receive` 가 해시 · 지도 · 판을 검사).
  - **리눅스 게이트**: RT PC(`ssh rtpc` · `/data/build/gate-run.sh` · 11 분 · DB 포함)로 크로스 OS 를 CI 없이 본다(#268).
- 따로 여는 mTLS 리스너(클라이언트 인증서 필수 · 브로커와 같은 CA · `probe_tls` 의 `client_ca_pem` 경로) · 인증서 Organization(tenant) → 로봇 확인 · 콘솔 JWT 리스너와 분리.
- `GET /files/v1/{kind}/{sha256}` · `Range` 이어 받기 · 모르는 해시 = 404 · 대기 관제는 답하지 않음(활성만 · ADR-081).
- 시험: 인증서 없음 · 다른 CA = 거절 · 이어 받기 · 짝이 같은 월드로 같은 바이트.

### S4. 관제 판단 (D4)
- 로봇마다 알림 관리: 연결 때 `current` · 예약 때 `next`.
- **받기 순서**: 동시에 받는 로봇 수 제한 · 쉬는 로봇부터.
- **교체 조건 ④**(ADR-039 Am.4 표 「로봇의 레이아웃」): 연결된 로봇이 모두 `next` 를 받아 두었다 — 상한 시간이 지나면 교체.
- **할당 가드**: 켠 참조가 관제의 `current` 와 다른 로봇은 할당에서 뺀다(새 미션 · 보류 미션 재개 모두) · 정해진 시간 안에 맞추지 못하면 알람(로봇 · 원인 = 받기 실패 / 응답 없음 · 알람 카탈로그 · 콘솔 번역).
- 시험: 쉬는 관제에 월드 도착 → 받기 대기 → 교체 / 상한 초과 → 교체 + 맞추지 못한 로봇 제외 · 알람 / 끊겼다 다시 연결 → 맞춤 → 할당 복귀 / 짐을 든 보류 로봇 재개는 새 참조를 켠 뒤.

### S5. 관제 옵션 (D4 · Master #263)
- 상한 시간 · 동시 받기 수 = 관제 옵션. `/config/sw-update`(결과 대기 시한)와 같은 관용구 — 관제가 저장 · `GET` / `PUT`(Administrator 이상) · OpenAPI 재생성 · `npm run gen:api`.
- 콘솔 관제 운영 설정에 칸 둘(기존 sw-update 칸과 같은 꼴 · `frontend_ux_conventions.md` 대조). 새 화면이 아니라 칸 추가라 디자인 요청 없이 기존 관용구로(#198 방침) — 어긋나면 그때 요청.
- 기본값 = S1 레이아웃 실측(데모 · 큰 현장 크기 가정)으로 정한다.

### S6. 대역 로봇 · 끝에서 끝 (D3 · D5)
- 대역에는 이 드릴이 요구하는 만큼만 넣는다 — 로봇 쪽 정본은 로봇 서버(ADR-070 Am.4 · #264). 로봇 서버가 개발 스택에서 N4 경로를 통과해 `run-local-stack` 이 `robot-serve` 로 바뀌었으면 드릴도 로봇 서버로.
- `MqttConduitRobot`: 알림 수신 → 받기 · SHA-256 검증 → 켜기 · 받아 두기 → 상태 보고 → 디스패치 참조 대조 · 경로 노드 확인 · 불일치 거절.
- 켜기 조건(D3 #265 · 리뷰 R4): 옛 레이아웃의 태스크를 쥔 채 재접속 → 새 `current` 는 받아 두기만 · 켠 것 = 옛 해시 → CancelTask 로 쥔 일이 없어진 뒤 켬. 리뷰의 재현 의사 코드를 드릴 · 시험으로.
- 개발 스택(`run-local-stack`) 드릴: 연결 → 받기 → 디스패치 / 다른 솔루션 시작(`InitFleet`) → 예약 → 받기 → 교체 → 켜기.

### S7. 문서
- `interface_contract.md` §3.3.1 을 꾸러미 받기로 일반화(작업지시서 팩은 같은 층의 다음 소비자) · conduit 계약 절 · 섞인 버전 · `deploy/README.md` · `dev_environment_guide.md`(리스너 주소 · 인증서).

### 로봇 쪽 (Pulse · ADR-087 D9)
- 로봇 서버의 관제 링크 전체(디스패치 수신 · 상태 보고 · 인터럽트) · 꾸러미 수신 · 검증 · 보관 · 켜기 · 노드 → `Waypoint` 변환 · 허락받은 경로 주행. S2 계약이 서면 시작할 수 있다.

## 범위 밖
- 작업지시서 팩 · 측위 맵 · 링크 속성(B101) 꾸러미 · VDA5050 맵 액션 매핑(N6) · 감지 장애물 공유(B108).
