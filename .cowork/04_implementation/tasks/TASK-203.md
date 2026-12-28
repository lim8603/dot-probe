# TASK-203 — 관제 ↔ 로봇 인계 체계 (ADR-088)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#535)** — S0 – S6 · 로봇 쪽 모두 끝 · 프로토콜 라벨 = 이월 B170(관제가 로봇과 말하는 채널이 conduit 하나뿐 · 계약 판은 투입 조건 구획이 이미 보임 · 두 번째 채널이 관제 런타임에 붙을 때) · S6 관찰 ①(시뮬레이션 관제의 걸쇠가 콘솔에 안 보임) = 이월 B171 〔닫기 전: **In Progress (#439) — S0 · S1 · S3 Done · S2 Done(시계 문턱 관제 옵션 `4160510b` · 측위 사유 `aa762427` · 짐 = TASK-205 S3) · 리뷰 003 Done · S5 의 걸린 비상정지 표시 · 해제 Done `e13567f8`(Lux #441 · 리뷰 2026-11-11 U1)** · S4 Done #478(TASK-202 S4 와 함께 `35b514eb`) · 남음 = S5 나머지(투입 조건 = 관제 계약 Done #531 `38585290` · `cf5a81d7` · 화면 = Lux `d83c5fd6` #530 · 「판정 안 함」 후속 = Lux · 프로토콜 라벨) → S6 드릴(Pulse · 장면 ① – ③ PASS · ② = merge `8767c80d` #531) · 로봇 쪽 투입 사유 표시 Done `364125db`(#529) · 문서〕 |
| 담당 | Forge + Lux + Sage · 로봇 쪽 = Pulse |
| Milestone | MS-005 |
| Intent | INT-003 · INT-004 |
| 유래 | Master #265 「관제와 로봇이 연결될 때 맵 · 시간 · SW 버전을 서로 확인하고 틀리면 다시 받고 맞추는 과정」 · 「InitRobot, SyncRobot 처럼」 · 접속 동기화 조사(세션 로그 `session_2026-10-09_002.md`) |
| 관련 | ADR-088 · ADR-087 / TASK-202 · ADR-051 Am.1 ~ 3 · ADR-039 · ADR-084 · ADR-080 · ADR-079 · ADR-035 / TASK-169 · ADR-070 Am.4 · 리뷰 2026-10-09 001 R3 · R4 |

## 조각

각 조각은 시험 먼저 · 이웃 경계 시험 · 변이 확인. 계약 편집(S1)은 관제 · conduit 대역을 같은 커밋 범위에.

### S0. 쥔 일 대조를 관제 무중단에도 (ADR-088 D4 · 계약 없이) — ✅ Done (#265)
- 결과: 스냅샷이 로봇의 원본 보고를 `reported_executing` 으로 따로 비춘다(관제 기억 `current_task` 는 그대로 — 디스패치 수락 직후 「없음」 프레임으로 비우면 로봇이 빈 것으로 보여 일을 하나 더 받는다) · `watch_lost_work` = 유예(Am.1 창) 뒤 `end_unclaimed_mission`(보류 또는 실패 · 상위 사유 = 기존 `RestoredUnclaimed` 를 「되찾지 않은 작업」으로 넓힘 — 상위 계약 무변경) · `TickDecision.released` → 런타임 · 서버가 세션 `forget_task`(끝난 목록에 넣어 늦은 보고가 다시 채우지 않음). 부팅 세대로 유예를 건너뛰는 빠른 길은 S1 계약 뒤.
- 「로봇은 실행 중 없음 · 관제는 그 로봇에 결속된 일이 진행 중」을 매 프레임 본다 → 유예(Am.1 창과 같은 값) 뒤 Am.1 경로(짐이 있을 수 있으면 보류 · 아니면 실패 · 상위 보고). `full_fidelity_state` 로봇만.
- 관제의 `current_task` 기억이 로봇의 「실행 중 없음」 보고로 비지 않는 것을 이 판정이 덮는다(지금 비는 길은 완료 목록 · `TaskFailed` 뿐).
- 시험: 디스패치 · 확인 → 로봇이 실행 중 없음을 계속 보고 → 유예 뒤 보류(받기 뒤) 또는 실패(받기 전) · 유예 안에 다시 보고하면 계속 · 끊김(침묵)은 기존 통신 두절 경로 그대로 · 스텁 로봇은 판정하지 않음.

### S1. conduit 계약 (ADR-088 D1 · D8 · ADR-087 D3 · D5 · R3 — TASK-202 S2 를 흡수) — ✅ Done (#267)
- 결과: 계약 판 2 · `RobotAnnounce` · `InitRobot`(+ `ReclaimVerdict`) · `SyncRobot`(범위 `layout`) · `HandoverAck` · `LayoutRef` · `LayoutSlot` · `BundleNotice` · 상태 칸 아홉(`boot_id` · `handover_boot_id` · `wall_clock_ms` · `utc_offset_s` · `mode` · `battery` · `localized` · `layout_active` · `layout_ready`) · 디스패치 칸 셋(`attempt` · `route` · `layout`) · `TaskFailed.attempt`. 포트 `probe-fleet-interface::handover` · 트레이트 기본 구현 `subscribe_announce` · `init` · `sync` · `RobotStateUpdated.handover` · `TaskSpec.attempt/route/layout` · `RobotTaskEvent::TaskFailed.attempt`. 어댑터 넷(gRPC · MQTT · hub) · 대역 둘(신고 · 자기 세대 인계만 받음 · 시도 번호 되돌림 · `layout_mismatch`). **정정**(ADR-088 D8): gRPC 형제 = `StreamAnnounce` · `Init` · `Sync`(관제가 부름) · init/sync 는 retained 아님(모든 신고에 인계 전체로 답함).
- 관제 코어: `Task.attempt`(원장에 함께 · 다시 나갈 때 = 재개 · 재배정 · 보내기에 올림) · 디스패치가 시도 번호 · 경로 노드 id · 레이아웃 참조를 싣는다 · **지난 시도의 `TaskFailed` 는 버린다**(번호 0 = 받음 · 섞인 버전) — 리뷰 R3 닫힘(S2 에서 당김). 완료 목록의 시도 번호는 싣지 않았다: 재개는 실패 뒤에만 오므로 지난 시도의 완료 사본이 새 시도에 닿을 길이 없다.
- `conduit.proto`: `RobotAnnounce`(부팅 세대 · SW 버전 · 계약 판 · 모델 · 장착 능력 · 신고 시각) · `InitRobot`(부팅 세대 되돌림 · 관제 세션 · 재접속 판정 · 레이아웃 `current`/`next` · 걸린 비상정지 · 멈춤 · 관제 시각 · 투입 판정 사유) · `SyncRobot`(범위 oneof — 첫 범위 = `layout` · 해시).
- `RobotState` 칸: 부팅 세대 · 받은 인계 세대 · UTC 벽시계(epoch ms) · 현지 UTC 오프셋 · 운전 모드 · 배터리 · 측위 여부 · 레이아웃 켠 것 · 받아 둔 것(메시지로 감싸 「칸 모름」과 「없음」 가름).
- `DispatchRequest` 칸: 시도 번호 · 허락한 경로 노드 id · 레이아웃 참조. 태스크 보고(완료 목록 · `TaskFailed`)가 시도 번호를 되돌린다. 거절 사유 `layout_mismatch`.
- 토픽: `/conduit/announce`(로봇 → · retained) · `/conduit/init`(관제 → · retained) · `/conduit/sync`(관제 → · retained). gRPC 형제 `Announce` · `StreamSync`.
- 관제 쪽 Rust: 어댑터가 새 칸을 `RobotStateUpdated` · 신고 이벤트로 · `TaskSpec` 의 경로 · 참조 · 시도 번호를 타입 있는 칸으로.
- 대역: 시험이 요구하는 만큼만(ADR-070 Am.4) — 신고 · 인계 수신 · 시도 번호 되돌림 · 레이아웃 참조 대조.

### S2. 관제 인계 · 투입 판정 (ADR-088 D1 · D2 · D7) — 시도 번호 대조는 S1 에서 끝남
- **앞부분 결과 (#268)**: 세션이 `subscribe_announce` 를 받아 스냅샷 `handover`(`robot_handover::HandoverInput` = 최신 신고 · 신고 번호(전역 카운터 — 다시 등록돼도 겹치지 않음) · 프레임의 인계 칸 · 수신 순간의 관제 벽시계)에 담는다 · 코어 `plan_handovers` = 모든 신고에 한 번 답하고, 받았다는 프레임(`handover_boot_id`)이 없으면 그 부팅의 프레임이 들리는 동안 5 초마다 다시 보냄 · 재접속 판정(자기 일 = 계속 · 끝난 일 = 취소 · 모르는 일 · 남의 일 = 보류 — `judge_reported_task` 의 판정을 함수로 뗌 · 다른 부팅의 프레임이면 판정 없음) · 교통 멈춤 · 시계가 멈춘 틱에도 답함 · 신고 없는 로봇 = 연결마다 경고 한 번 · **D4 빠른 길**(디스패치 때의 부팅과 지금 부팅이 다르면 유예 없이 잃은 일 처리) · 런타임 `Command::Init` + `send_inits`(관제 세대 = 실행마다 새 UUID · 걸쇠 · 관제 벽시계) · 동기 구동기도 같이. 레이아웃 알림 · `layout_generation` 은 비어 있다(→ TASK-202 S3 뒤 · Master #268 순서). 시험 = 코어 3 · 모듈 5 · 통합 `conduit_handover.rs`(hub + 대역 · 한 번만 받음).
- 신고 수신 → 재접속 대조(Am.2 표 + 부팅 세대) → `InitRobot` 발행. 로봇이 상태에 받은 인계 세대를 되돌리면 「인계됨」.
- 투입 판정(로봇마다 · 매 프레임): 인계 · 계약 판 · 레이아웃 · 시간 · 운전 모드 · 측위 · 능력 · 짐(ADR-035 판정 자리에 `load` 연결) → 할당 가드 + 사유 + 알람(카탈로그 · 로케일 셋).
  - ✅ **인계 · 초기화 · 모드 · 고장 · 바쁨 · 작업을 막는 알람**(ADR-079 Am.8 D8-5) = TASK-204 S4 Done(#274) — `RobotSnapshot::not_ready()`(로봇 상태 사유).
  - ✅ **계약 판 · 레이아웃 · 시간 · 능력**(#275 `f4cb74a4`) — 관제가 든 기준값(레이아웃 · 로스터 · 시계)이 필요해 스냅숏이 아니라 코어에서 판정한다: `servers/fleet/src/readiness.rs`(순수 판정) → `FleetCore::judge_readiness` · `takes_work`. 적용 = **새 일 할당 · 보류 재개**(D2 「충전 이외」 그대로 — 충전 · 주차 · 결속된 미션의 다음 태스크는 막지 않는다). InitRobot `not_ready` 에 관제 사유(`contract_unsupported` · `layout_mismatch` · `clock_off`).
    - 계약 판 = 포트 `ACCEPTED_CONTRACTS`(2..=`CONTRACT_VERSION`) · 알람 `robot_contract_unsupported`.
    - 레이아웃 = 로봇이 `layout_active` 를 보고하고 관제에 현재 레이아웃이 있을 때만 · 알람 없음(맞추지 못한 시한 알람 = TASK-202 S4).
    - 시간 = 프레임 수신 순간의 관제 벽시계와의 차 · 문턱 기본 1 s / 5 s · 오류 = 한 프레임에 투입 불가 · 알람 `robot_clock_off` 는 두 프레임 연속(경고 Caution · 오류 Warning) · 오프셋 = 세션이 프레임마다 관제 호스트 오프셋을 찍고 다르면 `robot_utc_offset_mismatch`(Caution · 할당 무관).
    - 능력 = **부착물 능력만**(포트 `capability::FITTED`) 대조 — 로봇은 장착한 것만 신고하고 로스터에는 소프트웨어 · 채널 능력도 있다. 빠진 능력이 필요한 일만 그 로봇에서 제외(접수 판정은 로스터 그대로 = 주문은 기다린다) · `robot_capability_missing`.
  - ✅ **짐** — ADR-037 은 받기로 끝나는 주문을 허용한다 → 관제가 주문 사이 짐을 기억해야 판정이 선다. Master #275 「단위동작을 열어 준다」 → ADR-035 Amendment 2 · **TASK-205 S3**(`670b9278` 판정 · `payload_mismatch` 사유 · 알람) · S4(`1d02224a` 원장 · 사람의 확인) · #279 콘솔(팝업 「짐」 · 확인 대화) 로 닫힘. ADR-088 D2 짐 행 정정(#279).
  - ✅ **측위 사유**(#531 `aa762427`) — 위치를 모른다고 알리는 로봇(`localized = false`)은 로봇 상태 사유 `not_localized` 로 투입 불가(`snapshot.rs` · 작업을 막는 알람이 있으면 그 사유가 먼저 · 첫 보고 전은 판정하지 않음). 전부터 경로를 세울 수 없어 일은 안 갔고, 이제 사유가 보인다. 화면 낱말 = Lux.
  - ✅ **시계 문턱 관제 옵션**(#531 `4160510b`) — `GET` / `PUT /config/clock-tolerance`(`warn_ms` · `error_ms` · 100 – 3600000 · warn ≤ error · 관리자 이상) · 관제 DB 저장 · 다음 틱 적용 · 재기동 · 이중화 인수 때 되살림 · 기본 = 솔루션 허용 오차(1 s / 5 s) · `interface_contract.md` §4.7. 콘솔 설정 칸 ✅ Lux #530 `73bdce2b`(관제 설정 「로봇 시계」 구획 · ms · 100 ms 단계 · 경고 > 투입 중지면 저장 잠김 · 옛 관제 404 = 구획 없음). 투입 사유 `not_localized` 낱말 ✅ `7135da6b`.
- 시도 번호: 사람이 재개할 때마다 올림 · 지난 번호의 보고 버림(리뷰 R3 초안 시나리오를 시험으로).
- 섞인 버전: 신고 없는 로봇 = 「인계 없는 로봇」 · 연결마다 경고 한 번 · 로봇이 알려야 하는 항목은 판정하지 않음.
- 관제 옵션: 시간 경고 · 오류 문턱(기본 = ADR-080 솔루션 허용 오차) — `/config` 관용구.
- 시간 판정은 UTC 차이로(오류 문턱 = 출생 신고 직후 투입 불가) · 현지 오프셋이 관제 호스트와 다르면 알람만(써머타임 — Master #265 현장 경험). 시험: 꺼진 사이 전환이 지나간 로봇(UTC +1 h) = 불가 → 시간 서비스가 맞춘 뒤 투입 / UTC 같고 오프셋만 다름 = 알람 · 할당 유지.

### S3. 걸쇠 · 재전송 (ADR-088 D5 · D6) — ✅ Done — 걸쇠 (#267 `71c45797`) · InitRobot 에 싣기 (#268 S2 앞부분) · 교통 멈춤 재전송 D5 (#271 · 간격 1 s — ADR-088 §#271)
- 관제 비상정지 = 걸쇠 상태 · 콘솔 해제 조작(Administrator · 감사) · 걸린 동안 신고한 로봇의 InitRobot 에 실음.
- 교통 멈춤 매 프레임 대조 · 다시 보내기(Pause · Resume 양쪽).

### S4. SyncRobot 범위 `layout` (TASK-202 S4 와 함께) — ✅ Done (#478 `35b514eb` · 결과 = TASK-202 §S4)
- 예약 때 `next` · 교체 때 `current` 를 SyncRobot 으로. 받기 순서 · 교체 대기 · 상한 = TASK-202 S4 · S5.

### S5. 콘솔
- 로봇 상세에 투입 조건(항목별 맞음 / 어긋남 · 사유) · 걸린 비상정지 표시와 해제 · 프로토콜 라벨(ADR-052 D2 — `RobotSnapshot` 에 채널 칸이 없다 · #291). 새 화면이 아니라 상세 카드의 칸이면 기존 관용구로, 아니면 디자인 요청.
- 투입 조건의 관제 계약 ✅ (#531 `38585290`) — 콘솔 프레임 `RobotLive.intake` = 사유 낱말(로봇 상태 하나 + 관제 판정) · 신고에 빠진 부착물 능력 · 신고 계약 판(`interface_contract.md` §4.7). 쥔 작업은 사유가 아니라 작업 때문에 알람 사유가 가려지지 않는다(`RobotSnapshot::unfit`). 시험 = 프레임 칸 · 코어 판정이 프레임까지 닿는 것. 화면 = Lux. 프로토콜 라벨은 채널 칸이 없어 남음 → **#535 이월 B170**: 관제 런타임에 붙은 로봇 채널은 conduit 하나뿐이고(`servers/fleet/Cargo.toml` = `probe-fleet-interface-conduit` 만 · VDA5050 어댑터는 매퍼만 있고 범위 밖 N6) 신고 계약 판은 투입 조건 구획이 이미 보인다 → 지금 라벨은 모든 로봇에 같은 글자라 식별 정보가 없다. 두 번째 채널이 관제 런타임에 붙을 때 채널 칸 · 라벨을 함께 넣는다.
- 계약 보강 ✅ (#531 `cf5a81d7`) — 입력이 없어 판정하지 못한 항목이 `refused` 에 없어 화면이 「맞음」으로 읽는 빈틈: `IntakeLive.not_judged`(`contract` · `layout` · `clock` · `payload` · `capabilities` · 첫 판정 전 다섯 다) · `readiness::Input`. 화면 반영 = Lux.
- 투입 조건 화면 ✅ (Lux #530 `d83c5fd6`) — 로봇 팝업 「투입 조건」 구획: 로봇 상태 · 통신 규약 판 · 레이아웃 · 시계 · 짐 · 부착물 능력을 맞음 / 어긋남(사유) / 판정 안 함(관제 `not_judged` · 항목마다 모자란 입력 · Lux #530 `bd3ed341` — 처음 판은 신고 판으로 추론해 판정 못 한 항목을 맞음으로 그렸다)으로. 판정 안 한 항목이 있으면 머리 = 「판정 안 한 항목 있음」 · 접힘. 막힘이 있으면 본문에, 모두 맞으면 세부 정보에 접힘, `intake` 없는 프레임은 구획 없음. `alarm:<코드>` 사유는 서 있는 알람의 문장 · 등급 색, 모르는 사유는 버리지 않고 코드 그대로. 세 언어 · vitest(판정 · 낱말 · 프레임 전달) · e2e(fleet-monitor 77 통과) · 사진첩 `dot-probe-lux/storages/album/t203-s5-intake/`(3 장면 6 장 · axe 0).

### S6. 드릴 · 문서
- 대역으로: 연결 → 신고 → 인계 → 투입 / 재부팅(세대 바뀜) → 쥔 일 정리 / 끊긴 동안 비상정지 → 돌아오면 정지 / 멈춤 유실 → 다시 보냄 / 레이아웃 바뀜 → 받기 → 켜기(일을 쥔 동안 켜지 않음 — 리뷰 R4).
- `interface_contract.md` conduit 절 · 섞인 버전 · `deploy/README.md`.
- **실스택 걸쇠 띠**(TASK-246 에서 옮김 · #442): 시뮬레이션 솔루션을 즉시 정지로 세워 관제 화면의 걸린 비상정지 띠 → 관리자 해제를 실제 스택에서 본다(e2e 는 대역으로 이미 확인). 개발 DB 에는 라이브에 묶이지 않은 관제 설치본 · 시뮬레이터 설치본이 없어 #442 에 못 했다 — 드릴 스택에서 초안 + 자기 관제 설치본 + 시뮬레이터 둘로. 서버 설정 주소로 라이브 관제를 넘겨받는 길은 #442 에 막았다(`fleet_live_reserved`).
- **드릴 결과(#529 · develop `f52b6175` 위 `pulse/s6-drills`)**
  - handover 세 판 PASS(REQ-165 R4 · R5 로 바뀐 판정으로) — ① 끊긴 동안 비상정지: 돌아온 로봇이 비상정지에 섬 ② 멈춤 유실: 다시 들은 지 1.7 s 에 섬 · 유지 10 s 동안 이동 0 프레임 · 관제 재전송 있음 · 1.91 m 떨어져 섬 ③ 작업 중 재부팅: 주문 `ORDER_FAILED`(상위 보고) · 재부팅 뒤 새 주문(CH) 완료. 증거 `storages/drill-529/s6-handover-run*.out` · `storages/handover-drill/run3-*`.
  - 실스택 걸쇠 띠 PASS(`deploy/drills/estop_latch_drill.py`) — 시뮬레이션 즉시 정지 0.6 s 안에 관제 `estop_latched` · 두 로봇 `ESTOP_REQUESTED` · `STOP_LATCHED` → 관제 재기동을 넘어 유지 → 라이브 화면 띠 · 관리자 확인 대화 · 해제 → 차량 리셋으로 알람 내려감. 화면 사진 `storages/drill-529/latch-*.png`. 시뮬레이션은 라이브 관제 주소(정규화한 호스트 · 포트)에 붙지 못해 드릴 관제는 gRPC 21069(`run-local-stack.ps1 -FleetGrpcPort` · 21062 = 에이전트 축 · 21063 = 이중화 짝 주소라 피함).
  - **관찰 ① 시뮬레이션 관제의 걸쇠는 콘솔에 나오지 않는다** — 관제 화면은 실행 중인 라이브의 관제만 그린다(`FleetView.tsx` `fleetEstopLatched` = `live` 필요). 시뮬레이션 관제는 라이브와 다른 주소이므로, 거기 걸린 걸쇠를 콘솔에서 보거나 풀 길이 없다(API `POST /estop/release` 만). 드릴은 같은 관제를 라이브로 재기동해 띠를 봤다.
  - **관찰 ② 다시 들은 순간 Pause 34 개를 16 ms 안에 재전송**(멈춤 유실 판 · `run3-interrupts.txt`) — 못 듣는 동안은 2.0 s 마다 하나. 밀린 상태 프레임마다 다시 보낸 것으로 보인다(ADR-088 §#271 간격 1 s). 로봇은 모두 수락 · 해는 없음.
  - 「레이아웃 바뀜 → 일을 쥔 동안 켜지 않음」 = **실스택 흐름으로는 닿지 않음** — 돌고 있는 관제는 새 world 를 예약만 하고 일이 끝난 뒤 바꾸고, 솔루션 다시 그리기는 라이브를 먼저 정상 정지(드레인)하며, 드레인은 끊긴 로봇의 일까지 기다린다(07:40 판 · 끊긴 CONDUIT-02 가 돌아와 일을 마칠 때까지 Stopping). 로봇 쪽 가드(`21d174c6` · `b1239999`)는 방어 겹이고 단위 시험이 지킨다. 받기 → 교체 → 켜기는 `layout_rollout_drill.py` 장면 2 가 본다.
  - 문서 ✅ — `interface_contract.md` §4.7 「인계의 섞인 버전」 · `deploy/README.md` 「로봇의 인계와 투입 조건」.

### 로봇 쪽 (Pulse · ADR-088 D9)
- 출생 신고 · 인계 수신(부팅 세대 대조) · 투입 사유 표시 · 로그는 UTC(오프셋 포함)로 · 상태 칸 · 시도 번호 되돌림 · 레이아웃 켜기 조건(ADR-087 D3 #265). ✅ 됨(Pulse · `5be90886` · `a207c4ec` · `d26fbb5b` · `121120a9` · `79b4a3a0` · `5f21fc74` · `d5f383e0` · `93b4dc89`) · 투입 사유 표시 ✅ (`364125db` · #529 — 인계를 받을 때 사유 낱말을 로봇 로그에 남김)

## 범위 밖
- 짐 유무 증거 사다리 자체(ADR-035) · 로봇 쪽 재부팅 영속 설계(Pulse) · SyncRobot 의 다른 범위(B100 · B101 · B108) · VDA5050 정식 매핑(N6).
