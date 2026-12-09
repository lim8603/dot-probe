# TASK-199 — ADR 빈 가지 메우기 (급한 것 당김)

> **ADR-094 (#301)**: S16 의 「접점 노드(도킹 직전 위치)」 = **진입 노드**(ADR-094 · #301 · Master 확정: 진입 노드에 도착 정지 → RF 채널 맞춤 → 설비와 연결 → PIO 허가 → 진입 링크). 작업 = TASK-221.

| 항목 | 값 |
|---|---|
| 상태 | **Done (#291)** — 잔여 주인 = S11 TASK-215 · N2 · N5 · N6 · 충전 관제 중계 TASK-216 · ②-b 편집기 · 도움말 + 디자인 36 TASK-214 B2 〔닫기 전: **In Progress (#243) — S1 ~ S8 Done** · Master(#232) 「H3 와 B79 를 묶어서 같이 처리(당겨서), 다른 급한 것도 당겨서 처리할 계획」〕 |
| 담당 | Forge + Sage (D 묶음 = 로봇 서버) |
| Milestone | MS-005 · MS-008 (D 묶음 = MS-006 · 로봇 서버) |
| Intent | INT-002 · INT-006 · INT-007 |
| 유래 | #232 ADR 빈 가지 감사 — [adr_gap_audit_2026-09-29.md](../../06_evolution/adr_gap_audit_2026-09-29.md). 같은 세션에 H1 · H2 · H7 을 메웠다(ADR-077 Am.2 · ADR-051 Am.2) |
| 관련 | 이월 B79(→ 이 TASK 로 승격) · B85 · B54 · B83 · B20 · TASK-195 · TASK-197 A2 · REQ-019 |


> **#545 번호 다시 매김 — 끝난 조각까지(Master 「이미 지나간것도 고쳐놓고」)** — 옛 S10-1 = **S12** · 옛 S10-2 = **S13** · 옛 S10-4 = **S14** · 옛 S10-5 = **S15** · 옛 S10-6 = **S16** · 옛 S10-7 = **S17** · 옛 S10-8 = **S18** · 옛 S10-9 = **S19** · 옛 S10-10 = **S20** · 옛 S10-11 = **S21**. 커밋 메시지 · 세션 로그 · 리뷰 · 요청서는 옛 이름 그대로다(기록).

## 1. 원칙

- **결정된 설계는 양쪽 가지를 다 만든다.** 동기화 · 재접속 · 인계 절차는 「같으면 계속 · 다르면 자동 처리 · 못 하면 알람」까지가 한 벌이다(Master #232).
- 조각마다 테스트를 먼저 쓰고 옛 코드에서 실패를 확인한 뒤 고친다 · 가지마다 변이 확인 · 리뷰 요청.
- 순서 = 현장 사고(충돌 · 이중 운반 · 무한 대기)에 가까운 것부터. 각 조각은 독립 커밋.

## 2. 조각

| # | 감사 | 내용 | 끝났다고 말할 조건 | Master 결정 |
|---|---|---|---|---|
| **S1** | **H3 + B79** | conduit 로봇에 인터럽트가 닿게 한다 — proto 에 인터럽트 rpc(gRPC) · 토픽(MQTT)(CancelTask · EmergencyStop · **Pause · Resume = 교통**) · 로봇(`conduit-robot` · 시뮬레이터)이 처리 · 전달 실패는 `Accepted` 가 아니라 거절 응답. 같은 뿌리: conduit 에 **태스크 실패 · 취소 신호**를 더해 취소된 conduit 태스크가 관제의 `current_task` 를 풀게 한다. #232 재접속 대조의 자동 취소도 conduit 로봇에 닿는다 | 교차로 드릴: conduit 로봇 둘이 한 구역을 두고 Wait → Pause 가 실제로 멈춘다 · E-Stop · 취소 전달 · 거절 테스트 | 없음(B79 트리거를 당김 — #232) |
| **S2** | **H9** | 연결 끊김 · 액터 죽음 — 보고 나이로 Offline 판정 · `robot_comms_lost` 알람 · 끊긴 로봇의 작업은 결속 대기(ADR-033 ⑥) · 액터 panic 감지와 그 로봇만 재시작 · 닫힌 채널로 보낸 명령은 조용히 버리지 않는다 | 로봇 보고가 끊기면 N 초 안에 Offline + 알람 · 액터 panic 뒤 재시작 테스트 | ✅ #237 Master: 기본 10 s · 관제 설정 화면에서 변경 |
| **S3** | **H19** | 운영 꺼짐(오버라이드) 전달 실패 복구 — 관제가 받았다고 답할 때까지 재시도 · 수동 `sync-fleet` 에 오버라이드 포함 · 화면에 「관제 미반영」 표시 | gRPC 를 끊은 채 링크를 끄고 → 되살리면 관제에 반영 · 그 사이 화면이 미반영을 보인다 | 없음 |
| **S4** | **H12** | 원장 장애 알람 — 기록기가 막히면 `fleet_ledger_stalled` 알람 · `/status` 칸 · 접수 거절 사유 코드(`FleetNotReady`) · #232 관문이 명령을 보류한 것도 같은 알람으로 | DB 를 멈추면 알람 · `/status` · 콘솔 배너 · 되살리면 내려감 | 없음 |
| **S5** | **H8** | 작업 대상 판정 — 상위 `steps` · 작업양식을 펼친 대상이 월드에 없으면 `DestinationUnavailable` · 경로 계획 실패면 route 없이 보내지 않고 `NoRoute` · Solution 이 빈 대상 · 모르는 동작을 조용히 바꾸지 않는다 | 오타 난 대상 = 수락 전 거절 테스트 · 경로 없음 = 전송 안 함 | ✅ #241 Master: D1 = 현장 옵션 `order_targets`(`id` / `auto` 기본 — 하나뿐인 포트 별칭을 id 로) · D2 = 수락 뒤 길이 없으면 보류 + `fleet_route_unavailable`. 설계 = [TASK-199_S5_design.md](../../03_design_artifacts/design_notes/TASK-199_S5_design.md) · ADR-037 Am.2. **Done #241** — 주차 · 충전 이동의 보류는 남김(설계 §3) |
| **S6** | **H15** | 재시작 뒤 이어 달리는 로봇의 교통 경로 재구성 — 되찾은 주행 로봇의 route 를 다시 세워 구역 요청 · Pause 대상에 넣는다 | 재시작 드릴: 이어 달리는 로봇이 다른 로봇과 같은 구역을 허가받지 않는다 | 없음 · **Done #242** — 설계 = [TASK-199_S6_design.md](../../03_design_artifacts/design_notes/TASK-199_S6_design.md) · ADR-051 Am.3 |
| **S7** | **H11** | SW 업데이트 실패 — 실패를 관제에 알려 hold 를 풀고(또는 사람 대기) 알람 · 준비 · 완료 신호 재시도 · hold 시한 · `sw_update_signals` 화면 | 설치 실패 → 로봇이 서비스 지점에 아무도 모르게 서 있지 않는다(알람 · 사람이 처리할 길) | ✅ #242 Master: **사람 대기 + 알람** · 시한 기본 20분 · 관제 설정 · 권한 정리(설치 · 업데이트 = Administrator · 등록 = Developer). 설계 = [TASK-199_S7_design.md](../../03_design_artifacts/design_notes/TASK-199_S7_design.md) · ADR-048 Am.6. **Done #242** |
| **S8** | H13 · H14 · H16 · H17 | 승격 · 고정의 런타임 집행 — 라이브에는 월드팩이 반드시 있다(예외 · 강제로도 비워 못 넘김) · 작업양식 핀을 런타임이 따른다(B85) · 롤백은 옛 월드팩을 되살린다(해시 대조) · 라이브 관제 설치본과 SW 핀 대조 | 테스트: 예외 승격이 팩 없이 라이브가 되지 않음 · 저장한 작업양식이 라이브에 흐르지 않음 · 롤백 해시 일치 · 핀과 다른 설치본 경고 | ~~B85 정책 · 롤백 의미~~ → **결정됨(#243)**: 핀을 따른다(승격 때 head 자동 고정) · 롤백 = 해시 대조로 옛 팩 되살림 · 불일치면 거절 |
| **S9** | H4 · H5 · H6 | 로봇 서버 안전 입력 배선 — Danger = 일시정지 · 재개 · 온도 · BMS 플래그 · 접촉기 · 스캐너 보호/경고 필드를 SafetyMonitor 에 · PoseQuality 속도 제한(Degraded 40 % · Lost 정지) · `LOCALIZATION_DEGRADED` 발행 · E-Stop 때 어태치먼트 정지(곁가지) | 시뮬레이션 입력으로 각 등급 동작 테스트 · RTOS 원칙(실시간 경로 할당 · 잠금 금지) | 없음(TASK-195 와 경계만 맞춤) · **담당 = Pulse**(#243 Forge 에서 이관 · 공유 크레이트 · 계약 변경은 메인 세션에 요청) · ✅ **#248 · #249**(merge `052132b5` · REQ-038 · 꼬리 = Pulse 세션 로그 #249 §다음 시작점) |
| **S10** | H18 | 설비 규약 실행 구동 — 관제가 `direct_comm` 규약을 읽어 PLC 핸드셰이크 · `PIO_TIMEOUT` · 자동 리셋 · 재시도. **설계부터**(구조 그림 → Master) | 설계 승인 | ~~범위 · 순서~~ → **#245 결정** = 설계 + 시뮬레이션 한 경로 + B50(§5) · ✅ **설계 승인 #253** = [TASK-199_S10_design.md](../../03_design_artifacts/design_notes/TASK-199_S10_design.md) · [ADR-085](../../03_design_artifacts/adrs/ADR-085_Equipment_Protocol_Execution.md) · N3 PIO 장치 · 실행기 = Pulse(#255 · #257 · #259) · **N1 계약 ⑴ ~ ⑸ Done #258**(`61321c2e` · `220725d9` · `a4df64c1` · `abef6523` · `8eeae998` · 갈래 경계 `60088519`) · 다음 = N1 ⑹ conduit proto · ⑺ `TaskBinding` → REQ |
| **S11** | H10 | 우선순위 — 할당이 `priority` 를 읽고 변경 RPC | 급한 주문이 앞선다 | 없음 |

영향 중간 · 낮음 항목은 감사 문서에 남아 있다. 각 조각을 하다가 같은 자리의 중간 항목(예: S2 에서 015 §3 명령 손실 · S4 에서 077 ⑤ 헬스 칸 · S8 에서 020 §3 검증 · 전환 원자성)을 만나면 그 조각에서 함께 닫는다.

## 3. 순서

S1 → S2 → S3 → S4 → S5 → S6 → S7 → S8(결정 뒤) → S9 → S10(설계) → S11.
TASK-193 의 남은 일(§22 L11 콘솔 · e2e G2 · M5 드릴 · R9 · R17)과는 번갈아 진행한다 — L11 은 디자인 회신 35 가 와 있어 S1 전에 끼울 수 있다.

## 4. 진행

- **S1 (#236)** — 설계 = [TASK-199_S1_design.md](../../03_design_artifacts/design_notes/TASK-199_S1_design.md) · ADR-052 Amendment 2. conduit 계약에 인터럽트 rpc/토픽 · 태스크 끝 사건 · `paused` 를 더했다. 세 어댑터가 실제로 보내고 답을 기다린다(거절 = `Rejected` · 2 s 무응답 = 오류). 최소 로봇 셋이 네 인터럽트를 처리한다. 관제는 전달 못 한 교통 Pause/Resume 을 다음 틱에 다시 보낸다. 곁가지: 관제가 끝낸 태스크를 차단기 실패로 세던 결함을 고쳤다(stub 에도 있었다). 드릴 = `servers/fleet/tests/conduit_interrupts.rs`(허브 + MQTT 로봇 둘 · 구역 다툼 → Pause · 취소 → 다시 할당 가능 · 비상정지 전파 · 거절된 Pause 재전송). 최소 로봇은 움직이지 않는다 — 「멈춘다」는 `paused` 보고로 확인했다(움직이는 conduit 시뮬레이터 = TASK-052).
- **S2 (#237)** — 설계 = [TASK-199_S2_design.md](../../03_design_artifacts/design_notes/TASK-199_S2_design.md) · ADR-052 Amendment 3 · ADR-056 Amendment. conduit 로봇이 1 s 마다 상태를 다시 보낸다(박동). 관제는 액터가 실제로 보고를 받은 때를 단조 시계로 적고, 판정 시간(기본 10 s · 3~300 s) 동안 아무것도 없으면 `silent` → 명단 Offline · 할당 제외 · Control 알람 `robot_comms_lost` · 든 작업은 그 로봇에 둔다(함대 비상정지 경로는 쓰지 않는다). 보고 채널이 닫히면 곧바로 `silent`. 액터의 동기 단계는 panic 을 잡아 그 단계만 잃고, 세 번 이어지면 액터를 멈춰 그 로봇을 `silent` 로 읽는다. 큐에 못 넣은 교통 인터럽트(큐 참 · 액터 멈춤)도 다음 틱에 다시 판단한다(리뷰 2026-10-03 001 R2). 판정 시간은 관제 설정: 관제 뷰 기어가 「관제 설정」 다이얼로그가 되어 보존 두 칸 + 「통신 끊김 판정」 칸 · `GET/PUT /config/comms`(Administrator) · 관제 DB `ledger.fleet_settings` 에 저장(짝이 복제 · 원장에 닿으면 적용) — 보존 설정도 같은 표로 옮겨 짝 전환 때 값이 바뀌던 곁가지 결함을 닫았다. 드릴 = `servers/fleet/tests/conduit_comms_lost.rs`(서 있는 로봇은 판정 시간을 넘겨도 Online · 연결은 연 채 침묵하는 로봇은 3 s 뒤 Offline · 알람 · 태스크를 예비 로봇에 주지 않음 · 복귀 · 알람 해제). 감사 015 §3 「명령 손실」은 같은 자리라 함께 닫았다(디스패치 · 취소 · 차단기 리셋의 전달 실패를 경고로 남기고 다시 시도되는 길을 확인).
- **S3 (#238)** — 설계 = [TASK-199_S3_design.md](../../03_design_artifacts/design_notes/TASK-199_S3_design.md) · ADR-068 Amendment 4. Solution 이 「관제가 받았다」를 세대 번호로 든다(`solution_override_delivery` · 마이그레이션 0094) — 쓰기 · 지우기 · 승격 승계가 같은 트랜잭션에서 세대를 올리고, 관제가 답한 전송이 그 전송이 담은 세대까지 `delivered` 를 올린다(`GREATEST` · 세대를 행보다 먼저 읽음). 통지 · 수동 `sync-fleet`(이제 오버라이드 포함) · 5 s 일꾼 · `InitFleet`(시작 · 관제 인계)이 모두 같은 기록을 남긴다. 실패 사유 셋(`unreachable` · `refused` · `no_fleet`) · `GET /solutions/{id}/overrides/delivery`(`pending` = 실행 중 ∧ 밀림). 화면 = 「지금 꺼진 것」 배지에 「관제 미반영」 글자 · 경고 아이콘 · 팝오버 머리에 사유 · 마지막 시도 · 밀린 동안만 5 s 마다 다시 읽음. 검증 = 통합 `a_change_the_fleet_missed_is_shown_and_sent_again_until_it_answers`(대역 관제 꺼짐 → 밀림 · 사유 → 거절 구분 → 되살림 → 일꾼 한 걸음에 반영 · 수동 sync 포함 · 늦은 옛 답 · 실행 중 아님) · 변이 넷 모두 잡힘 · vitest · e2e 한 칸.
- **S4 (#238)** — 설계 = [TASK-199_S4_design.md](../../03_design_artifacts/design_notes/TASK-199_S4_design.md) · ADR-077 Amendment 3. 원장 상태 `LedgerHealth` 를 `Ledger` 가 든다(기록기 쓰기 실패 ∨ 5 s 점검 `SELECT 1` 실패) · 틱이 `원장 막힘(연결 전 포함) ∨ 명령 관문 보류` 로 상태 알람 `fleet_ledger_stalled` 를 올리고 내린다 · `RunState` · `/status` 에 `ledger_stalled` · 접수 거절은 `FleetNotReady`(gRPC 응답 · 콘솔 영수증 — 막힘이면 곧바로, 5 s 기다리지 않음) · 취소 · 상태 조회는 `UNAVAILABLE` 그대로. 콘솔 = 띠(`data-ledger-stalled`) · 주문 추가 막힘 사유 · 주문 다이얼로그 `FleetNotReady` 문구 · 로케일 셋. 검증 = 통합 `a_database_lost_while_idle_stands_as_an_alarm_until_it_answers`(Proxy 로 DB 를 끊으면 쓸 것이 없어도 알람 · `/status` · 접수 곧바로 거절 → 되살리면 내려감) · `a_ledger_known_down_refuses_at_once` · 틱 단위 · e2e 한 칸 · 변이 둘(점검 빼기 · 곧바로 거절 빼기 — 둘째는 옛 5 s 를 재현).
- **S6 (#242)** — 설계 = [TASK-199_S6_design.md](../../03_design_artifacts/design_notes/TASK-199_S6_design.md) · ADR-051 Amendment 3. `confirm_dispatch` 가 로봇이 받아들인 경로를 `Task.route` 에 적어 미션 DAG 와 함께 원장에 남긴다(마이그레이션 없음). 틱의 `restore_routes`(보고 대조 뒤 · 교통 판정 앞)가 보고된 실행 태스크가 결속 · 목표가 있는데 경로가 없는 로봇의 경로를 다시 세운다 — 적힌 경로 → 없으면 현재 위치에서 재계획. `RobotInput.paused`(로봇 보고)로 재시작 직전의 멈춤을 다시 들어 Grant 에 Resume 이 나가고, 남은 구역이 없으면 곧바로 풀어 준다. 못 세우면 Pause + `fleet_route_unavailable`(S5 알람에 합류) · 다음 틱 재시도. 검증 = 단위 다섯(구역을 빼앗기지 않음 · 보낸 경로 그대로 · 멈춤 재시작 넘어 유지 → 비면 Resume · 마지막 구역 풀림 · 경로 없음 Pause + 알람 → 재계획) + `task.rs` 직렬화 한 개 + 드릴 `robots_driving_through_a_fleet_restart_are_not_let_into_one_zone`(옛 코드 = 구역에 풀린 로봇 둘). 변이 다섯(호출 · 멈춤 다시 들기 · 경로 기록 · 닫힌 쪽 Pause · 드릴의 호출) 모두 잡힘. 남김 = 충전 · 주차 이동의 재시작 의미(설계 §4).
- **S7 (#242)** — 설계 = [TASK-199_S7_design.md](../../03_design_artifacts/design_notes/TASK-199_S7_design.md) · ADR-048 Amendment 6. 관제: `SoftwareUpdateSettled`(FAILED = 세워 둠 + `sw_update_failed` · ABANDONED = hold 태스크 · 미션 실패 → 주문 실패 · 로봇 복귀) · hold 감시(30 s 재신호 · 실패 뒤 멈춤 · 재시작 뒤 되살린 hold 즉시 재신호) · 시한 알람 `sw_update_overdue` · `/config/sw-update`(기본 20분 · 5 ~ 240 · `ledger.fleet_settings`). Solution: 마이그레이션 0095(`abandoned` · `fleet_reported_at` · 목록 뷰) · 결과를 관제가 답할 때까지 재전송 · 준비 신호 중복 처리(쌍 단위 advisory lock · 잊은 실패 다시 알림) · `GET /sw-update-signals` · `POST …/retry` · `POST …/abandon`(Administrator · 감사). 콘솔: 소프트웨어 「업데이트 기록」 탭 · 관제 설정 칸 · 알람 문구 셋. 권한 정리: 클라 `solution:sw:install`(서버 `require_sw_install` 의 거울) — 설치 패널 · 에이전트 발견(승인 · 재결속 · 호스트 정보)이 따른다. 검증 = 관제 단위 여덟 · 설정 통합 둘(DB) · Solution 통합(대역 관제 · 가짜 에이전트 · 동시 신호 여덟 = 행 하나) · e2e 둘 + 설정 e2e 확장 · 변이 = 관제 다섯 · Solution 여덟(권한 핸들러 변이 하나는 라우트 미들웨어가 같은 문이라 살아남음). Solution 쪽은 서브에이전트가 쓰고 주 세션이 스위트를 다시 돌려 재현했다. 곁가지 실결함: 재시작 직후 재신호 타이밍(시계 0 근처에서 「30초 전」이 0 으로 잘림).
- **S8 결정 (#243 · Master)** — ① **B85 = 라이브는 작업양식 핀을 따른다**. 핀 버전은 승격 순간의 head 로 자동 고정한다(솔루션은 작업양식 id 만 선언 · `master_pins_for` 그대로). 버전을 손으로 고르는 기능은 ADR-065 「후속 후보」로 둔다. ② **롤백 = 옛 월드팩을 되살린다** — 승격 때 기록한 해시와 저장된 팩을 대조해 같으면 되살리고, 팩이 없거나 해시가 다르면 롤백을 거절하고 사유를 보인다. 현장 흐름 = v4 저장 → 라이브 복제 → 기존 라이브 정지 → 복제본 승격(게이트 + 전환 한 번 · 옛 라이브 은퇴 · 관제 승계) → 시작. 곁 결정 = 이월 B91(드라이런 · ADR-071 기각 대안 재개) · B92(무중단 라이브 전환 · ADR-020 §후속). 구현은 리뷰 005 처리 뒤.
- **S8 (#243)** — 설계 = [TASK-199_S8_design.md](../../03_design_artifacts/design_notes/TASK-199_S8_design.md) · ADR-020 Amendment(#243) · ADR-065 Amendment 2. ① 라이브에는 언제나 월드팩 — 초안 승격은 경로 판정과 무관하게 조립하고, 팩이 없으면 강제 · 예외와 무관하게 409 `live_needs_world_pack`(게이트 행은 남음) · 팩 기록이 없는 라이브는 시작하지 않음. ② 롤백 = 은퇴 솔루션의 기록된 팩 복원(`world_packs::pack_for` 가 해시 재현까지 검사) · 없음 `rollback_pack_missing` · 불일치 `rollback_pack_mismatch`. ③ 작업양식 = 솔루션의 것 — `job_templates::runtime_skeletons`(라이브 · 은퇴 = 핀의 스냅샷 · 초안 = 선언한 head · Master 「권고대로」)를 `InitFleet` · `SyncFleet` · 게이트가 함께 읽음. ④ SW 핀 드리프트 경고 — 상세 `fleet_sw_drift` · 관제 카드 한 줄 · 라이브 시작 로그. ⑤ 검증 + 전환 한 판 — 전환 UPDATE 에 `version` 조건(`changed_while_promoting`). 콘솔 = 승격 · 시작 거절을 사유 코드로 3 언어(`errorText`). 시험 = lifecycle 다섯(옛 코드 다섯 실패 · 판정-전환 틈은 DB 트리거로 재현) · `job_template_runtime.rs` 둘(옛 코드 둘 실패) · `fleet_sw_drift` 하나(옛 코드 실패) · vitest 하나. 기존 강제 승격 시험 16개는 `common::make_assemblable` 로 팩을 세운 뒤 승격하게 고침(거동이 바뀐 자리 = 「강제 승격이면 팩 없이도 라이브」 단언 하나).

## 5. #245 결정 · 현장 사실 (Master 질의응답)

상세 = `members/lim8603/workspace/session_logs/session_2026-10-03_009.md` §결정 · §현장 사실. 현장 사실은 Master 의 선례로 기록한다(지시와 구분).

- **S9 (Pulse)** — 범위에 **로봇 서버의 업데이트 안전 응답**을 붙인다: `managed_sw.proto` `QuerySafety` 에 답한다(주행 · 태스크 진행 · 적재 · 비상정지 · 고장이면 거절). 지금 로봇 서버는 답하지 않아 에이전트가 「구현 안 함 = 진행」으로 설치한다. 근거 = ADR-048 Amendment 7.
- **S10 범위(Q8)** = 설계 + **시뮬레이션 설비 · 시뮬레이션 로봇으로 한 경로를 끝까지**(계약 · 상태기계 · 시한 · 알람 · 시험 · 정상과 시한 초과 / 실패 둘) + **B50 `TaskBinding`**(작업 → 설비 포트). 실물 수준 전부는 첫 실설비 때.
- **S10 현장 사실**
  - F1 — **기본 = 로봇과 설비가 직접 핸드셰이크**(로봇 PIO ↔ 설비 PIO) → 상태기계는 로봇 서버(Pulse 와 경계). 브라운필드 · MCS 없는 고객은 **간혹 관제가 대신** — (가) 로봇의 핸드셰이크를 관제가 설비 PLC 와 대신 · (나) MCS 의 주문 역할(설비 요청 → 관제가 주문 = 이월 B27 자리). **스피드 도어**(온도 · 습도 유지용 고속 셔터)는 대부분 관제가 대신 — 경로 위 설비라 관제 쪽 실행 갈래의 첫 소비자. → 포트 · 설비 규약에 「실행 주체(로봇 / 관제)」 칸.
  - F2-2 — 재시도까지 실패: **빈 로봇 = 상위에 보고**(설비 쪽 사유 코드 · 잦은 실패 → 점검 유도) · **짐 = 무조건 사람**(TASK-169 보유 잠금).
  - F2-3 — 이재 도중 시한 초과 = **비상정지가 기본값** → 사람. **#253 Master 정정: 「무조건 비상정지」** — 옵션이 아니다(ADR-079 Am.1 「정지 등급은 모델 설정이 낮출 수 없다」와 같은 쪽) · 「이재 중」 = PIO 단계 중 짐이 실제로 옮겨지는 구간(S10-1-1: 양쪽 자재 센서 중 하나라도 처음 상태에서 바뀐 뒤).
  - 남은 세부(도어 · 충전기 신호표 확정 · RF 채널을 맞추는 시점 · 신호 순단 보호 값 · 라이트 커튼 뮤팅)는 설계 때 묻는다. → S12 ~ S17 답 = `session_2026-10-05_002.md` §11(채널 맞춤 = 접점 노드 도착 때 등).
  - **F-RF(#253 Master · C-02 답)** — RF PIO 는 대부분 상용품이라 제품이 여럿이다. **한 로봇에는 보통 같은 모델만** 단다 — 같은 모델 여러 개(로봇 A = 모델 AA 둘)는 흔하고, 한 로봇에 다른 모델을 섞는 것(로봇 C = 모델 A + B)은 드물다 · 브라운필드(오래된 설비가 많은 곳)에서는 요구가 있을 수 있다. → PIO 장치 드라이버 = 모델마다 하나 · 로봇 모델 설정이 장치 수 · 드라이버를 선언(같은 모델 여럿은 처음부터) · 포트마다 어느 장치를 쓸지는 로봇이 자기 설정으로(관제 계약 밖) · 모델 혼합은 구조가 막지 않되 S10 밖 · 로봇 능력은 `pio_rf` / `pio_ir` 로 두고 「포트 쪽 모듈 제품군 ↔ 로봇 모듈 제품군」 대조는 그런 현장이 나올 때 포트 칸 하나로.
  - **S18 ~ S21(#253 Master · Pulse §7-7 R1 ~ R4)** — S18 이재 장치(컨베이어)는 **5 단계 「설비 보내기」에서** 돌기 시작한다(멈추는 조건 = **로봇 자기 짐 센서** · #255 Master 답 · 이재 장치는 시작만 하고 단계를 막지 않는다 · 7 단계 출력 전에 센서가 목표 상태여야 한다 = ADR-085 D13 `transfer` · `transfer_done`) · S19 재시도하지 않거나 다 쓴 **이재 전 실패도 원래 위치로 돌아간 뒤 ALL_OFF** · S20 `PAUSE` = 단계 시한을 멈추고 기다림 · 대부분 **설비가** 자기 사유로 낸다(로봇이 내는 일은 거의 없다) · `ERROR` = 이적재 중 **자기 쪽 문제를 상대에게 알리는** 신호(양쪽 모두 · 즉시 실패) · S21 **비상정지 상태 = 로봇이 `ERROR` 를 낸다**(자기 이상을 상대 설비에 알림).
  - **로봇 PIO 장치(#253 Master 「권고대로」)** — 입출력 맵 쓰기 경로가 아니라 장치 인터페이스를 새로 둔다(Pulse 권고: 입출력 맵은 문자열 키 해시맵이라 장치 주기에 할당 · 규약이 이미 방향별 8 비트 + 상대 하나). 코드 이름 = `PioPort`(장치 인터페이스 관례 `~Port`) · **문서 · 대화 낱말 = 「PIO 장치」** — 「포트」는 도메인의 설비 포트(이재 · 적재 지점)에만 쓴다. 관계 = 설비 포트는 「어디와」(접점 노드 · 규약 · `comm_id`) · PIO 장치는 「무엇으로」.
- **S11 (Q9 · F5)**
  - 이번 범위 = **배정 대기 중인 주문의 순서만** 우선순위대로(같으면 접수 순) · 일하는 로봇을 빼앗기는 B89.
  - 변경 입구 = MES gRPC + 콘솔 주문 목록(Manager 이상) · **배정 대기 중인 주문만**(배정된 주문은 「이미 배정된 주문」 거절) · 감사 기록.
  - 오래 밀린 주문 = 관제 설정 옵션 「시간이 지나면 자동 상향(aging) / 그대로 둔다」 + 상향까지의 시간(기본 = 그대로 둔다 · 자동 상향은 화면 · 감사에서 구분).
