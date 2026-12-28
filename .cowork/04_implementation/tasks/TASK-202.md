# TASK-202 — 관제 → 로봇 레이아웃 꾸러미 받기 (ADR-087)

> **ADR-094 (#301)**: 레이아웃 꾸러미 형식은 **`probe.layout.v2`**(ADR-094 · TASK-221 S1 `75aeaefc` · #301) — 링크 = 자세 · 회전 허용 · 정밀 · 노드 = 인식 거리 · 꾸러미 = 전역 인식 거리 · 노드 제약 상수 `no-rotation` · `dock`. 아래 S1 결과의 `v1` 서술은 그때의 것.

| 항목 | 값 |
|---|---|
| 상태 | **Done (#528)** — S1 · S3 · S4 · S5 Done(콘솔 = Lux `35661829` · merge `4442f8e2`) · S2 = TASK-203 S1 · S6 Done(Pulse 드릴 · merge `af9944ee` · 스택 판 #497 장면 1 · 2 PASS) · S7 문서 Done #528(`interface_contract.md` §3.3.1 꾸러미 받기 · §4.7 conduit 레이아웃 · 섞인 버전 · `deploy/README.md` · `dev_environment_guide.md` §2-6 · D7 「레이아웃 칸 없는 로봇」 연결마다 경고 `a7440854`) |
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

### S3. 로봇용 HTTPS 리스너 (D6) — ✅ Done (#271)
- 결과:
  - **리스너** = `servers/fleet/src/bundle_files.rs` — `GET /files/v1/{kind}/{sha256}` · 콘솔 리스너와 따로 · TLS 면 `PROBE_TLS_CLIENT_CA` 필수(없으면 기동 거절 — 브로커와 같은 규칙) · 인증서 Organization 이 로봇 테넌트가 아니면 403 · 모르는 해시 · 종류 = 404 · `Range`(한 구간 · 접미 · 끝 열림) = 206 / 416 · 여러 구간 · 못 읽는 값 = 200 전체(RFC 9110) · `ETag` = 해시 · `immutable`.
  - **바이트** = `bundle_shelf.rs` 공유 선반 — 현재 · 예약 레이아웃 둘만 · 해시마다 한 번 만든다 · 관제 루프를 거치지 않는다(선례 = `SwUpdateConfig`). 런타임은 매 틱 `send_inits` 머리에서 갱신(인계 없는 틱에도) · 동기 구동기(`server.rs`)도 같은 선반(URL 없음).
  - **알림** = `InitRobot.layout_current` · `layout_next` 에 `{kind, map, hash, size, url}` · 세대 = 0(로봇은 인계마다 알림을 처리 · 세는 일 = S4 `SyncRobot`).
  - **로봇 확인** = `probe_tls::robot_tenant_of`(첫 Organization — 브로커 rumqttd 와 같은 규칙 · 32 자리 소문자 16 진) · 피어 인증서 = `probe_tls::TlsPeer`(`ConnectInfo`).
  - **배선** = `CONDUIT_FILES_LISTEN`(바인드) · `CONDUIT_FILES_URL`(로봇이 닿는 주소 · `0.0.0.0` · `::` 바인드면 필수 · 리스너와 다른 스킴이면 기동 거절) · 브로커와 같은 자리 = 리스를 쥔 뒤(대기 관제는 열지 않는다) · 기본 URL 은 첫 인계 전에 정한다. 로컬 스택 `-Conduit` = `127.0.0.1:8443`.
  - **시험**: 선반 4 · Range 3 · 테넌트 2 · 기본 URL 3 · 런타임 인계 1 · 실 mTLS 통합 4(로봇 = 200 · 206 · 416 · 404 / 서비스 인증서 = 403 / 인증서 없음 · 다른 CA = 응답 없음 / CA 없는 TLS = 기동 거절). 변이 7 모두 잡힘. 실 바이너리(`fleet-serve` TLS · 데모 월드) + Python `ssl` = 받은 4,650 B 의 SHA-256 = 알림 해시.
  - 「짝이 같은 월드로 같은 바이트」 = S1 결정성 시험(같은 월드 → 같은 바이트)이 이미 고정.
- 남김: 콘솔 · 원장에 레이아웃 해시를 드러내는 길은 없다(S5 콘솔 때) · 받기 알람 · 순서 = S4.

### S4. 관제 판단 (D4) — ✅ Done (#478 `35b514eb`)
- 결과(#478):
  - **있던 것** = 할당 가드(`readiness::judge` `Unready::Layout`) · 계약 `SyncScope::Layout` · `layout_ready` · 레이아웃 세대 · 로봇 서버의 레이아웃 sync 처리(`fleet_link.rs` `take_sync` → 받기 · 쥔 일 없을 때 켬) → 로봇 쪽 변경 없음.
  - **판정** = `servers/fleet/src/layout_rollout.rs`(순수 · 시험 4) — 예약 레이아웃이 현재와 다르면 그것을 쥐지 않은 연결 로봇에게 한 번에 `LAYOUT_FETCHES_AT_ONCE`(4) 대씩 · 쉬는 로봇 먼저(id 순) · 받아 두면 자리가 다음으로 · 끊긴 로봇은 자리를 내줌 · 모두 쥐었거나 `LAYOUT_TAKE_LIMIT`(1 분)이 지나면 교체 허락 · 예약이 바뀌면 처음부터. 레이아웃을 보고하지 않는 로봇(D7)은 빠진다.
  - **교체 조건 ④** = `ReservedWorld.layouts_ready` · `FleetCore::set_layouts_ready` · `try_swap_world` 가 현재 world 가 있을 때 봄 · runtime `hold_swap_for_layouts` 가 코어 틱 앞과 `install_world` 의 교체 시도 앞에서 정함(연결 로봇이 있는데 예약 즉시 교체되지 않게).
  - **알림** = runtime `send_layouts`(`send_settings` 뒤) — 로봇마다 `SyncRobot` `Layout {current, next}`(받는 로봇에게만 `next`) · 현재 = 켬 · 예약 = 받아 둠으로 판정 · 재전송 = 설정과 같은 `SettingsTracker`(`shown_after`) · 1 분 넘게 못 맞추면 `robot_layout_not_taken`(Warning · 로봇 알람 · 해제 = 맞춤).
  - **시험이 잡은 결함** = 교체는 코어 틱 안이라 그 틱의 「켜라」 알림이 앞 세대로 나가 로봇이 버림 → `send_layouts` 머리에서 판정을 다시(세대가 오름).
  - **시험** = 판정 4 · runtime 1(예약 → `next` 알림 · 교체 안 됨 → 받아 둠 보고 → 교체 → `current` = 새것 · 더 높은 세대) · 관제 스위트 게이트 1,276 통과(14:21 – 14:24).
  - **남김** = 상한 · 동시 수 = 관제 옵션(S5) · 인계(`InitRobot`)는 예약 중 새로 붙는 로봇에게 `next` 를 그대로 실음(드묾 · 동시 제한 밖) · 알람 번역 = Lux(🖌) · 짐 든 보류 로봇 재개 · 끊겼다 다시 연결 = 기존 가드 · D3 로 맞춤(실 드릴 = S6).
- 아래는 계획 원문.
- **순서 = TASK-252 S0 다음(Master #475)**. 근거 = 재시작 드릴 판 e(#471 · #475): world 교체 뒤 옛 레이아웃을 든 로봇이 `layout_mismatch` 로 할당에서 빠진 채 알람 없이 25 분 — 라이브 솔루션 전환에서도 같은 무언정지가 난다.
- 로봇마다 알림 관리: 연결 때 `current` · 예약 때 `next`.
- **받기 순서**: 동시에 받는 로봇 수 제한 · 쉬는 로봇부터.
- **교체 조건 ④**(ADR-039 Am.4 표 「로봇의 레이아웃」): 연결된 로봇이 모두 `next` 를 받아 두었다 — 상한 시간이 지나면 교체.
- **할당 가드**: 켠 참조가 관제의 `current` 와 다른 로봇은 할당에서 뺀다(새 미션 · 보류 미션 재개 모두) · 정해진 시간 안에 맞추지 못하면 알람(로봇 · 원인 = 받기 실패 / 응답 없음 · 알람 카탈로그 · 콘솔 번역).
- 시험: 쉬는 관제에 월드 도착 → 받기 대기 → 교체 / 상한 초과 → 교체 + 맞추지 못한 로봇 제외 · 알람 / 끊겼다 다시 연결 → 맞춤 → 할당 복귀 / 짐을 든 보류 로봇 재개는 새 참조를 켠 뒤.

### S5. 관제 옵션 (D4 · Master #263)
- **설계 #482** — `GET` / `PUT /config/layout-rollout` 하나에 두 값: `take_limit_s`(교체가 로봇을 기다리는 상한 = 로봇이 알린 레이아웃을 못 쥔 채 경고가 서기까지) · `fetches_at_once`(한 번에 받는 로봇 수). 사슬 = `drive_stall` 선례 그대로(`layout_rollout_config.rs` 원자 값 · 범위 · `fleet_settings` 키 `layout_rollout` 저장 · 복원 · `wire` 본문 · `openapi` · 런타임은 매 틱 읽음 · 경고 추적기 시간도 매 틱 맞춤).
  - **기본값 = 8 대 · 120 s**(지금 상수 4 대 · 60 s 에서 올림 · AI 판단 · 보고). 근거 = S1 실측 데모 꾸러미 4,650 B / 노드 27 ≈ 노드당 170 B → 노드 2,000 현장 ≈ 350 KB · 한 대 순환(알림 → 받기 · 검증 → 다음 상태 보고) ≈ 3 s 가정 → 4 대 · 60 s 면 ≈ 80 대만 받고 교체돼 나머지가 교체 뒤 한꺼번에 받으러 몰림(제한의 취지와 반대) · 8 대 · 120 s = 200 대 ≈ 75 s · 300 대 ≈ 113 s. 동시 8 × 350 KB ≈ 2.8 MB 는 제어 메시지(작음)를 밀어낼 크기가 아님.
  - **범위** = 상한 30 – 900 s(짧으면 큰 꾸러미가 상한에 걸림 · 길면 새 솔루션 시작이 로봇을 기다리는 시간이 현장이 라인 전환을 기다릴 시간을 넘음) · 동시 1 – 32(1 = 가장 느리지만 무선을 가장 덜 씀 · 32 넘으면 제한의 뜻이 없음).
  - 콘솔 칸 둘 = Lux(🖌 · `FleetSettings.tsx` 의 drive-stall 칸과 같은 꼴 · 서버 · 생성물 커밋 뒤 해시 알림).
  - **결과 #482**: `layout_rollout_config.rs`(원자 값 둘 · 범위 · 시험 2) · `fleet_settings` `LAYOUT_ROLLOUT` 저장 · `restore_layout_rollout` · `wire::LayoutRolloutSettings{,Update}`(PUT 은 두 값을 함께) · `openapi`(문서 둘 · 스키마 둘 · `openapi.json` · `generatedFleet.ts` 재생성) · 런타임 = 매 틱 설정값으로 `plan()` · 경고 추적기 시간(`SettingsTracker::set_undelivered_after`) · 옛 상수 `LAYOUT_FETCHES_AT_ONCE` · `LAYOUT_TAKE_LIMIT` 지움. 시험 = 통합 2(권한 · 범위 · 한 값만 보내면 400 / DB 저장 → 다음 실행 복원).
  - **콘솔 #484(Lux) · S5 Done #485** — `35661829`(관제 설정 「레이아웃 교체」 절 · 두 값 한 PUT · 범위 밖 저장 잠금 · 그 경로가 없는 관제에서는 절을 뺌 · 관리자 편집) · merge `4442f8e2` · e2e `fleet-monitor` · `solution-fleet` · `users` 75 통과 · 사진첩 `storages/album/484-fleet-settings`(axe 위반 새로 0) · 메인 확인 = merge 뒤 tsc · eslint · vitest 688. 알려진 한계(세 절 공통) = `GET` 이 일시 실패해도 「옛 관제」로 읽고 절을 뺀다.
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
- 로봇 서버의 관제 링크 전체(디스패치 수신 · 상태 보고 · 인터럽트) · 꾸러미 수신 · 검증 · 보관 · 켜기 · 노드 → `Waypoint` 변환 · 허락받은 경로 주행. ✅ 됨(Pulse · `5be90886` · `fa7400a8` · `a207c4ec` · `aaffd8fd` · `375acb89` · 일을 쥔 동안 켜지 않음 `21d174c6` · `b1239999` · #528 대조)

## 범위 밖
- 작업지시서 팩 · 측위 맵 · 링크 속성(B101) 꾸러미 · VDA5050 맵 액션 매핑(N6) · 감지 장애물 공유(B108).
