# TASK-221 — 도킹을 도크 안으로 들어가는 경로로 (ADR-094 · ADR-089 대체)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#303) — S0 – S6 · S3b Done**(#303: S6 `48af31ad` 데모 랙 = 설비 도크 · 링 노드 = 진입 노드 · e2e 시드 승격은 빈 DB 확인 남음 / S3b `c1a36513` 출생 신고 `drive` + 관제 접수 · 배정 가드 — 로봇이 `drive` 를 채우는 일 = Pulse / `3ba7d9b6` 높이 미도달 = 알람 `LIFT_HEIGHT_NOT_REACHED`(기본 Critical) + 원인 `LiftHeight` · 그 자리 멈춤(Master #303 · ADR-094 D5 정정) / Pulse merge `5a891058`(도킹 재작성 · 포크 이재 · 리뷰 R1 · `drive` 채움) / 남음 = Pulse: 포크 감시를 알람 + `LiftHeight` 로 바꿈 · 가상 모델 `[fork]` · 데모 월드 드릴 → S7) · (#301: S5 = `c309a4c9` 백엔드 · `50d63ddd` 편집기 · 지도 표시 · 레이아웃 인식 거리 자리 = 디자인 요청 39 · S6 = 프로토콜 시드는 S4 에서 도크로 · **데모 IR 의 창고 랙을 설비 도크로 고친다**(Master #301 「고치는데, 다음 세션에서」 — 리허설 현장 · Pulse 드릴의 본보기) · `4265af82` · `f4e498ba` · `5d775716` · `8ae4517b` · `f31b4ac3` · WSL 전체 게이트 초록 `f31b4ac3` — 1회차에 관제 감시자 시험 하나가 Windows 빌드와 겹친 부하에서 한 번 늦음 · 단독 10/10 · 바이너리 10/10 · 2 · 3회차 초록) · S3b(배정 전 가림) = 출생 신고에 기구학 · 이재 면 칸이 먼저(Pulse 계약) — Master 「ADR 갈아엎어야 하는 일 · 최우선」 · 「나머지는 권고대로」 · ADR-094 **Accepted**(#301 「권고대로. 승인」) |
| 담당 | Forge + Lux + Sage · 로봇 쪽 = Pulse(계획 = Pulse `session_2026-10-14_001.md` §Pulse 수정 계획 ⓪ – ⑦) |
| Milestone | MS-005 · MS-007 |
| Intent | INT-003 · INT-004 |
| 유래 | Pulse #300 여파 조사 · 메인 #301 재대조(analyst 셋 · 핵심 주장은 원문으로 확인 · 상세 = 메인 `session_2026-10-14_002.md`) |
| 관련 | ADR-094(정본) · ADR-089(대체됨) · ADR-066 · ADR-085 · ADR-087 · ADR-090 D7 · ADR-079 · ADR-075 · B101(흡수) · B15(도크 이탈 대기 신호) |

## 1. 목표

ADR-094 대로 도킹을 경로망 위의 주행 하나로 정리한다 — 접점 = 도크 안의 마지막 노드(`dock` · `no-rotation`) · 진입 링크 자세 ·
접점 기준 오프셋 · 이동에 작업 정보 · 로봇의 도킹 자세 계산 · `dock_pose` · 포트 `pose` 걷기. 메인 몫을 끝내고 Pulse 몫(로봇 도킹
재작성)이 이 계약 위에 선다.

## 2. 영향 지도 (#301 대조 · 비시험 A 뜻 바꿈 / B 문서 · 주석 / D 신설 · 시험 C)

| 범위 | A | B | D | C |
|---|---|---|---|---|
| `probe-world`(포트 · 오프셋 · 규약 단계 · 링크 · 꾸러미) | 6 | 2 | 5 | 4 |
| Solution(`world_ir` · 오버레이 · 개체 · openapi) | 2 | 9 | 3 | 4 |
| 계약(`probe-fleet-interface` · conduit.proto · 변환 · `probe-handshake` 문서) | 9 | 7 | 3 | 4 |
| 편집기 · 로캘 | 5 | 17 | 5 | 2 |
| 관제(`fleet_core.rs` · `order_manager.rs` · `fleet.json`) | 14 | 6 | 4 | 9 |
| 승격 검사(`gate_geometry.rs`) | 3 | 0 | 2 | 신설 |
| 시드(`demo-world.ir.json` · `seed-protocol-port.ps1` · `run-local-stack.ps1` · e2e) | 1 | 1 | 0 | 3 (+4 조건부) |
| 문서(ADR · 용어집 · Task · 리뷰 포인터) | 20 | 22 | 1 | — |

함정 셋(조사에서 나옴): 링크 칸은 `WireRouteLink` · `unfold`(`entity.rs`)에도 넣어야 읽을 때 사라지지 않는다 · `RouteLink {` 리터럴
26 개 · `EquipmentStep {` 13 파일 · 꾸러미 `from_bytes` 는 형식 문자열을 엄격히 비교(판 올림 = 옛 로봇 거절).

## 3. 조각

- **S0 ADR-094 승인 · 문서 대체** — ADR-089 Superseded · `adr_registry.md` · 부분 정정(ADR-066 결정 5 · ADR-085 · ADR-087 · ADR-090 D7 ·
  ADR-079 문구) · 용어집(접점 노드 · 진입 노드 · 진입 링크 · 도크 · 충전 접점) · Task 포인터(TASK-199 S10 설계 · S10_D11 · TASK-199
  S10-6 · TASK-204 · TASK-183 · TASK-202 · TASK-206 · TASK-209) · 리뷰 판정 포인터 · B101 이월에서 꺼냄 · TASK-220 생성기 조건.
- **S1 계약 조각 1 — 링크 · 노드 칸 + `probe.layout.v2`**(Pulse 를 먼저 푼다 · 결정 의존 없음) — `RouteLink` · `WireRouteLink` ·
  `LayoutLink` · `from_graph` · `LINK_KEYS` · `validate_links` · 노드 상수 `no-rotation` · `dock` · 노드 인식 거리(꾸러미 전역 값 기본
  20 cm + 노드별 덮어쓰기 · Master #300) · 해시 시험.
- **S2 계약 조각 2 — `EquipmentStep`** — `dock_pose` 선택 칸으로(S7 에서 지움) · conduit 거절 걷기 · 접점 기준 오프셋 · 접점 정지
  허용 오차 · `protocol.rs` Dock · Undock · `Branch` 설명 · `plan.rs` 문서(`DriveTo::ContactNode` 이름 = Pulse 와 맞춤) · 알람 카탈로그에
  「접점에서 포크 높이 미도달」 코드(ADR-094 D5 런타임 최후 방어 · 발행 = Pulse) · 받을 때 거절 사유 셋 「진입 / 반대 링크 없음」 · 「진입 링크를 달릴 수 없음」 · 「이재 면이 도크를 향하지 않음」(D8 · 옛 `CANNOT_DOCK` 대신).
- **S3 관제** — 접점으로 가는 이동에 작업 정보 싣기(`pending_task_spec` · 충전 `charge_nav_spec`) · 자세 가드 걷기(`Unworkable::Pose` ·
  `fleet_port_pose_missing` · `undockable*` · `judge_undockable` · `contact_node_dock` 대체값 · 로캘 셋) · 대피 이동 후보에서 접점 빼기 ·
  포트 없이 접점을 직접 지목한 이동 막기 · 배정 전 진입 링크 자세 × 기구학(능력 칸은 Pulse 출생 신고와 맞춤).
  → **S3b** ✅(#303 `c1a36513`) 배정 전 가림 = 출생 신고 `drive`(Pulse #302 ③ 칸 모양 그대로) · 도크마다 능력 · 접수 「능력 있는 로봇 없음」.
- **S4 승격 검사** — 신설(ADR-094 D9 · 반대 링크 필수 · 진입 도착 헤딩 = 반대 출발 헤딩) · 오판 셋 고침 · 면제 · 신설 시험.
- **S5 Solution 오프셋 · 편집기** — 접점 기준 오프셋 새 키 · 마이그레이션(그때 다음 번호 · 지금 0103) · openapi · `gen:api` · 편집기
  (「바라보는 방향」 걷기 · 링크 카드 자세 · 회전 · 정밀 · 노드 상수 · 지도 표시 · 포트 지정 때 노드 상수 함께) · 로캘 세 언어.
- **S6 시드 · e2e** ✅(#303 `48af31ad`) — demo IR WH 도크를 링에서 떼어 냄(도크 안 접점 · 진입 · 반대 링크) · `seed-protocol-port.ps1` · `DEMO_PATROL` ·
  `demo_world.rs` · e2e.
- **S7 걷기** — Pulse 도킹 재작성 merge 뒤 `DockPose` · `dock_pose` · 포트 `pose` 완전 제거.
- **S8 신호 없는 이재**(#305 · 설계 승인 대기) — 현장 답(Master #305): **「신호 없이 이재도 많이 해, 이건 상위 시스템과의 믿음의 영역이지」** —
  수동 랙 같은 설비는 로봇과 신호를 주고받지 않는다. 짐이 거기 있는지 · 자리가 비었는지는 설비가 확인해 주지 않고 상위 시스템의 말을 믿는다.
  지금은 표현할 수 없다: 로봇은 규약 없는 설비 작업을 움직이기 전에 거절하고(`check_equipment` — 짐은 자기 핸드셰이크로만 옮긴다),
  핸드셰이크는 규약마다 PIO 상대(유선 · RF)와 신호 역할을 요구한다(`probe-handshake` `convert.rs`). 그래서 데모 랙(S6 · 규약 없음)의
  받기 · 놓기가 S6 부터 거절된다 — 데모 월드 도크 드릴의 선행.
  - 현장 답 2(Master #305 — 받기에서 짐이 없음을 언제 아는가): **로봇 모델에 따라 다르다.** 옛 모델은 지시대로 팔레트가 있다고 보고
    진입했고, 그런 현장은 대개 진입하는 설비 · 버퍼 포트 쪽에 재하 감지 센서가 있었다. 요즘 로봇은 진입 전에 센서로 앞에 짐이 있는지와
    팔레트 규격(유로 · US 등)을 감지하고, 사이드 포크로 팔레트 구멍에 맞춰 조절해 들어가기도 한다. → 「들기 전 감지」는 모델의 선택
    능력이다. 덧붙임(Master #305): 요즘은 대부분 재하 감지 센서 — 「내 앞 30 cm · 50 cm 에 물체가 있다」를 알리는 거리 감지 센서를 단다.

- **P-포크 이재(Pulse)** — 접점에서 포크로 들고 · 내려놓는 이재 단계(지금 이재 장치 = 컨베이어뿐) · 다가가는 높이(받기 = 적재면 아래 · 놓기 = 위) ·
  행정 = 로봇 모델(ADR-094 D4). 이월하지 않는다(Master #301 「권고대로」) · Pulse 도킹 재작성(②) 바로 뒤.

순서 = S0 → S1 → S2 → S3 → S4 → S5 → S6 → (Pulse 재작성 merge) → S7. Pulse 는 S1 뒤 ①(레이아웃 경로에 링크 자세) · S2 뒤 ②
(도킹 · 이탈) → P-포크 이재로 들어간다.

## 4. 이 Task 밖

- VDA5050 어댑터 3.0 매핑(연결 안 됨 · `rotationAllowed` 는 3.0 에 없음 · 경로를 옮기지 않음 · theta 0 고정 · 2.x 칸 이름) — 이월 후보.
- 도크 이탈 대기 신호(B15) · 일을 마친 로봇의 쉬는 자리(관제 주차 정책) · 접점 제자리 높이 바꾸기(B125) · 자동 주행 중 리프트 안전
  규칙(B124).
