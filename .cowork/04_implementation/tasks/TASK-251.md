# TASK-251 — 무선 끊김 결함 고침 · 신호강도 보고와 음영 지역 지도 (ADR-110)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#706)** — A1 – A4 · B1 – B5 · C1a · C1c · E · S1 · S2 Done · 남음 = S2 의 드릴 · S3(묶음 4) |
| Milestone | MS-005 Fleet |
| 담당 | 관제 = Forge(메인) · 로봇 · conduit 계약 · robot-sim = Pulse · 콘솔 레이어 = Lux · 검증 = Sage |
| 근거 | 점검 = [network_link_loss_audit.md](../../03_design_artifacts/design_notes/network_link_loss_audit.md)(위험 11 · 몫) · 결정 = [ADR-110](../../03_design_artifacts/adrs/ADR-110.md) · 세션 로그 #458(메인) · #459(Pulse) |
| 연결 | 리뷰 2026-11-17 001 R1(`e5d6a533` = 점검 위험 5 해소) · TASK-213 S0(`fleet_link_lost` 로봇 쪽 링크 알람) · ADR-103(release 창 · 안전 = 로봇 스캐너) · ADR-093 C 갈래(단절 주입) |

> **#634 번호 다시 매김** — 옛 C1b = **S1** · 옛 C2 = **S2** · 옛 D = **S3**. 끝난 조각(A1 – A4 · B1 – B5 · C1a · C1c · E)은 옛 이름 그대로다.

## 1. 왜

무선이 기본인 현장(도메인 원칙 P7)에서 끊김은 일상이다. 점검이 찾은 결함 가운데 둘은 안전 · 오더에 닿는다 — 끊긴 로봇의 release 점유가 미션 종료와 함께 풀려 남에게 가고(위험 1), 응답이 끊긴 배정을 다른 로봇에 다시 준다(위험 2 · 이중 수행). Master 는 끊김 지점을 보고 받아 맵 위 음영 지역 지도로 그리기를 원한다(ADR-110).

## 2. 지켜야 할 것

- 끊김은 비켰다는 증거도 · 안 받았다는 증거도 아니다 — 모르면 마지막으로 안 상태를 쥐고, 다시 들릴 때 판정한다(리뷰 R1 과 같은 규칙).
- 링크 값은 교통 · 할당 · 속도에 쓰지 않는다(ADR-110 D6).
- conduit 계약 판은 한 번만 올린다 — 위험 3(끝난 사실을 상태 프레임에)과 ADR-110 D1(`LinkReport`)을 같은 판에.

## 3. 조각 (순서 = 메인 · `project_state.md` 📨 칸)

- **A 관제 결함(메인 · 먼저)**: A1 위험 1 — 끊긴 로봇의 미션이 끝나도 release 점유는 다시 들려 위치 · 정지가 확인될 때까지 쥔다 · A2 위험 2 — 응답이 없고 로봇도 침묵이면 「안 받음」이 아니라 「모름」으로 붙잡고 다시 들릴 때 인계로 판정 · A3 위험 8 — 다시 붙은 뒤 연속 수신해야 배정 · A4 위험 9 — 끊김이 길어지면 알람 등급만 올림(재배정 · 점유 해제는 사람 확인 뒤).
- **A 설계(#458)**
  - **A1 Done `7fec7d76`** — 끊긴 로봇의 경로가 지워질 때(취소 · 철회 · 만료 · 정지 — 모두 `clear_route`) 경로 · release 끝을 `UnheardWay` 로 보관 · 노드 점유가 마지막 보고의 `route_next` 부터 release 끝까지 잡는다 · 다시 들리고 그 작업을 더는 수행하지 않을 때 놓는다(수행 중이면 `judge_reported_task` 가 멈춤을 보내고 계속 잡음) · 새 경로를 받으면 버림. 틱 맨 앞에서 「이번 틱에 안 들리는 로봇」을 적는다(경로를 지우는 `reconcile_reports` 보다 앞).
  - **A2 Done `88e3ec7f` 「응답 없음 = 모름」**(짝 = B2 의 같은 시도 실패 중복 기록 막기 `eb3a153a` · B1 – B4 merge `d9c43f19` · `0d5344b5` · `342e129a`) — 경로 확인: conduit 은 10 s 안에 답이 없으면 `NotConnected` → 런타임 `take_answer` 의 `_ =>` → `dispatch_not_taken` → 다시 배정. 어댑터는 「안 보냄」과 「보냈는데 답 유실」을 가르지 못한다 → **답 없음은 모두 「모름」으로 그 로봇에 붙잡고**(경로 유지 · 다른 로봇에 안 줌 · `awaited` 처럼 `send_decided` 가 막음) **다음으로 들린 보고로 판정**: 그 작업을 수행 중 = 확인(`confirm_dispatch`) · 아니면 안 받음(`dispatch_not_taken`). 로봇이 들리면 비용은 한두 틱 · 끊겨 있으면 A4.
  - **A3 위험 8 Done `427cd7af` (#460)** — 다시 붙은 로봇은 연속 수신 N s(기본 = 끊김 문턱의 절반 · 5 s) 뒤에 배정 후보. 알람 해제도 같은 문턱(히스테리시스). 구현 = 세션 `judge_silence` 가 끊긴 뒤 다시 들린 로봇을 `settling` 으로 둠 · 보고 간격이 창(문턱의 절반) 미만으로 창 길이만큼 이어져야 풀림 · 간격이 창을 넘으면 다음 보고부터 다시 셈(보고 하나 뒤 조용함 = 풀리지 않음) · `NotReady::Settling`(새 일 없음) · `detect_comms_lost` 는 `settling` 동안 알람을 그대로 둠 · 보고 자체(위치 · 교통 · A1 · A2 판정)는 바로 읽음 · 시험 = 세션 단위 · 코어(분기 빼면 실패 확인) · conduit 통합(`conduit_comms_lost` 복귀 단계).
  - **A4 위험 9 Done (#460 · 서버 · 콘솔 칸 = Lux)** — 끊긴 로봇이 작업 · 점유 · 「모름」 배정을 쥔 채 T(기본 5 분 · 설정)를 넘으면 `robot_comms_lost` 를 Danger 로 올림(사람 확인) · 자동 재배정 · 점유 해제는 하지 않는다(이중 수행 · 충돌) · 사람이 주문 취소 · 로봇 내림으로 푼다.
    - 설계(#460): 「쥔 것」 = 작업 · 미션 · 충전 · 주차 · 대기 이동 · 복귀 이동(`busy_robots`) · 경로 · `unheard_ways`(A1) · `unanswered`(A2). 끊긴 시각 = 코어가 로봇별로 적음(틱 시뮬 시각 · 들리면 지움). T 넘고 쥔 것 있음 = Danger(같은 코드 · 등급 상승 전이 · 문구에 T 분) · 쥔 것 없음(빈손으로 꺼짐 = 밤에 끈 로봇) = Warning 그대로 · 쥔 것을 사람이 풀면 Warning 으로 내려감 · 다시 들려 안정되면 지금처럼 자동 해제. T = 끊김 설정(`StoredComms` 에 `danger_after_mins` · serde 기본 5 · 범위 1 – 60) · REST `/config/comms` 응답 · 갱신에 칸 추가(갱신은 생략 가능 = 옛 콘솔 호환) · 런타임이 틱마다 코어에 넣음(주행 정체 한도와 같은 길) · 콘솔 칸 = Lux(🖌 · 생성물은 메인).
- **B 로봇(Pulse)**: B1 위험 4 로봇 링크 알람 → B2 위험 3 + ADR-110 D1(계약 판 하나) → B3 위험 6 묵은 프레임 → B4 위험 7 카운터 publish → B5 위험 11 + ADR-110 D3 robot-sim 신호장 · 조용한 끊김 주입.
- **C 신호강도(메인)**: ADR-110 D4 최신값 · 약전계 알람 · 끊김 사건 → D5 10 분 분석 · 저장 · REST.
  - **C1a Done `6977a333` (#460)** — 포트 `LinkSample` · conduit `link_from_pb` · 스냅숏 보고마다 덮어씀 · `RobotLive.link` · 생성물. **C1c Done `b040ef2f`** — 보고 간격 ≥ 3 s = 끊김 사건(시작 · 길이 · 마지막 · 다시 들은 위치 · 직전 표본) · Actor → 채널 → ledger `link_drops`(0017) · 틱 밖.
  - **S1 관제 쪽 끝 `51ed1705b` (#664)** — 알람 `robot_link_weak`(Warning · 매체 · 신호 · 문턱 · 가까운 노드) = 보고된 신호가 문턱을 10 초 밑돌면 서고 문턱보다 5 dB 넘게 세지면 내려간다. 보고에 신호가 빠지면 그 시간만큼 판정을 이어 가고, 끊겼거나 막 돌아온 로봇에는 세우지 않는다. 교통 · 할당 · 속도는 읽지 않는다. 설정 = `/config/comms` 의 `weak_wifi_dbm` · `weak_cellular_dbm` · `weak_after_secs` · `link_drop_gap_secs`(범위 · 기본 = `interface_contract.md` §5.3.5). 남은 것 = 콘솔 칸 넷(Lux) — 넣을 때까지 `fleetSettingsForm.test.ts` 의 「hold every value …」 하나가 실패한다.
  - **S2 Done `145687ecf` (#706)** — 로봇 액터가 믿는 자리의 보고와 끊김을 채널로 넘기고(틱은 하는 일 없음), 지킴이 하나가 지도 · 2 m 칸 · 날 · 매체로 더해 10 분마다 `ledger.signal_cells`(0029)에 보탠다. 보태기만 하므로 재시작 · 넘겨받기 앞뒤와 두 관제의 쓰기가 모두 남고, 답을 잃어 다시 보낸 쓰기는 한 번만 센다. DB 가 없으면 메모리에 모아 두고(최대 5 만 줄) 넘친 것은 세어 로그에 남긴다. 보존 정리는 `link_drops` 와 함께 90 일. `link_drops` 에 지도(`map_id`)와 `rebooted` 를 더했다 — 다시 켜진 로봇의 공백은 전파의 증거가 아니라 지도에서 뺀다. 같은 지도에서 배치를 고쳐도 값은 이어지고, 다른 지도의 값은 섞이지 않는다. 열쇠 · 표본 · 등급 기준 = ADR-110 Am.2. REST = `/signal/cells` · `/signal/zones` · `/signal/drops`(`interface_contract.md` §5.3.9). 남은 확인 = robot-sim 신호장 주입에서 칸 지도까지의 드릴(§4).
- **S3 콘솔(Lux)**: 신호 지도 레이어 · 음영 구역 목록.
  - **읽는 곳** = `/signal/cells`(칸) · `/signal/zones`(목록) · `/signal/drops`(끊긴 자리의 점 · 선 `from` → `to`). 등급의 뜻 · 거르기 · 한도 = `interface_contract.md` §5.3.9. 자리는 모두 지도 m 이고, 칸의 `x` · `y` 는 칸의 가운데 · 한 변 = `window.cell_m`. 시각은 Unix ms.
  - **빈 값** — 목록에 없는 칸 = 로봇이 간 적 없음(자료 없음). `grade: unknown` 과 `median_dbm` · `low_dbm` 의 `null` = 갔으나 신호를 말한 로봇이 없음. 둘 다 「약함」으로 그리지 않는다. `window.observed_since_ms` 의 `null` = 이 지도에서 모은 것이 아직 없음, `window.map_id` 의 `null` = 켠 배치 없음.
  - **매체** — 빼고 부르면 같은 자리에 매체마다 칸이 따로 온다. 문턱이 달라 섞어 그리지 않고 하나를 고르게 한다. `unknown` = 링크를 보고하지 않는 로봇.
  - **값의 굵기** — dBm · dB 는 5 dB 칸에서 어림한 값이다. `samples` 는 로봇이 머문 시간(초)에 가깝다. `drops_per_hour` 는 `observed_since_ms` 부터 지금까지(적어도 한 시간)로 나눈 것이다. 구역의 `drops: 0` = 신호만으로 음영인 곳.
  - **때** — 배치를 고쳐도 같은 지도면 값이 이어진다. 다른 지도로 바꾼 날은 비어 있는 것이 맞다. `observed_since_ms` 로 「언제부터 모은 지도」를 보인다. 10 분마다 바뀌므로 자주 다시 부르지 않는다.
  - **문구** — 운영 이력 사건 `signal_dead_zone_found`(인자 `medium` · `x` · `y` · `area_m2`)의 세 언어 문구가 필요하다. 없는 동안은 관제의 영문 한 줄이 그대로 보인다.
- **E 드릴**: robot-sim 주입으로 끊김 장면(이동 중 · 작업 중 · 간헐) 끝에서 끝. **Done (#472)** — `link_loss_drill.py` 장면 1 – 5 · across PASS(23:20 – 23:37 · 드릴 집 W1 · W2 · 관제 고침 `ca90acc3` · `16d28f2d` · `ecb61429` · `21072496` · 로봇 고침 `ac98fdcc` · `a63a4637`).

## 4. 확인 (끝났다고 말할 조건)

- A1 · A2 = 끊긴 로봇 장면의 순수 코어 시험이 고치기 전 실패 · 고친 뒤 통과 · 관제 스위트 · clippy.
- B · C = 계약 판 대조 시험 · robot-sim 주입 드릴에서 끊김 사건 · 셀 지도가 나온다.
- S2 의 드릴(대본 #713 · **실제 스택 합격 #714**) = `deploy/drills/signal_map_drill.py` + 신호장 `deploy/robot-sim/signal-shade.toml`: 끊긴 자리 · 음영 구역 하나 · 약한 칸 · 정상 칸이 신호장대로 나온다.
- E = 끊김 드릴에서 점유 이중 할당 0 · 이중 수행 0 · 무언정지 0.
