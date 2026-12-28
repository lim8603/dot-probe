# TASK-262 — 코드 다이어트 2 차 (죽은 코드 · 중복 · 출시 전 호환 경로 · 드문 순서 처리 정리)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#580)** — S0 – S5 끝 · S4 merge `91483e1e`(계약 판 7 한 판 · ADR-113 새 칸 · 대역 로봇 · `core/probe-auth`) · S5 = Sage 리뷰 `review_2026-12-20_003.md` 8 건 처리 merge `0d1dabb3` · `998dceb5` · 게이트 = Windows Rust · WSL 전체(develop `0d1dabb3` 이후 · 실패 0) · r8 30/30 × 2 · 남김 = B175(말하지 않은 배터리 · 공개 전) · TASK-261(복원 해시) · 〔옛 줄〕 S4 결정 실행(C-D2 · F14 계약 판 접기 · A8) → S5 Sage 리뷰 · 공개 전 최소선(TASK-256 §5B) |
| Milestone | MS-005 (가로지름 · 동작 불변 정리 — 끝난 마일스톤의 코드도 다룬다) |
| Intent | INT-001 ~ INT-007 |
| 담당 | Forge(서버 · core · 계약 · 도구) + Pulse(로봇 쪽 몫) + Lux(콘솔 알림 · 생성물 뒤 확인) + Sage(리뷰) |
| 근거 | Master #558 다이어트 기준 · Master #563 「다이어트 세션은 정식으로 다시 진행해야겠네?」 → 「응 새 TASK로 등재하고 스캐쥴 잡아줘」 |
| 입력 | 처리 목록 `members/lim8603/workspace/session_logs/archive/diet_triage_561.md`(§#563 재검토 포함) · 감사 넷 `diet_audit_{solution,fleet,core,agent_plugins_tools}.md`(같은 폴더 · 2026-12-12 코드 기준) |

## 0. 기준 (Master #558)

- **판단 기준 스킬(#570 · Master 「응 정리 스킬 만들어」)** — 정리를 계획 · 감사 · 실행 · 검수하는 세션과 서브 에이전트는 전역 `code-cleanup`(원본 `lim8603/orca-extensions` `skills/code-cleanup`) + Probe 덧붙임 `.claude/skills/probe-code-cleanup/SKILL.md` 를 먼저 읽는다 — 위임 지시문에도 그렇게 적는다. 아래 기준과 §2A 의 남김 사례가 그 스킬에 모여 있다.

- **지운다** — 죽은 코드 · 중복 · 출시 전 호환 경로(배포된 곳 없음 · ADR-091 D1″) · 리뷰로 자란 드문 순서 처리 중 「드물고 · 드러나고 · 사람이 바로잡을 수 있는」 것(분류 = 메모리 review-triage).
- **남긴다** — 조용한 오류 · 안전 · 오더 유실 · 되돌릴 수 없는 일을 막는 처리.
- **묻는다** — ADR · 받아들인 결정을 뒤집는 것은 Master 에게 하나씩(§3 S0).
- **방식** — 서브에이전트에게 묶음째 맡기지 않는다(#558 · #561 에 사용량 한도로 반쯤 옮긴 코드가 남았다). Forge 가 조각마다 「게이트 → 커밋」 · 좌석 몫은 📨 · 🖌 칸으로.

- **WASM 커널 크레이트(ADR-112 · Master #570)** — `probe-world` · `probe-event` · `probe-math` · `probe-motion` 의 판정 코드와 WASM 바인딩 · 빌드는 콘솔이 아직 부르지 않아도 지우지 않는다(콘솔과 서버가 같은 판정 = 같은 시뮬레이션). S1 묶음 B 의 C6 · C2 를 되돌렸고(`bf80280d`), 바인딩이 부르는 C9(이벤트 로그 질의 메서드)는 남김으로 바꾼다.

## 1. 1 차 몫 — 끝남

- 좌석 다이어트 merge #561 = Pulse `bbebeadb`(−2,356 줄 · L1 gRPC 전송 은퇴 · C3-7 · C3-8) · Lux `0f32dac5`(−554 줄).
- Forge #563 `f3394a92` = C1 `probe-filter` 크레이트 · C3 · C5 · C15 probe-math · C4 probe-alarm 죽은 API · S1 · S6 시험 준비 코드 공통화(`seed_release` · `seed_robot`) · S3 · S13 · S14 · 문서 목록 셋 · wasm 해시.

## 2. 남은 항목 (처리 목록 번호 · 감사 표 번호)

- **계약 · proto · 생성물이 닿는 것** — S2 + F11 티켓 없는 업데이트 신호 · S5 + F16 세션 없는 플릿(대역 플릿 포함) · C24 `SubmitOrderRequest` 12 · 13 `reserved` · C17 `StageCommand.download_url` · C19 `common.proto` 안 쓰는 메시지 · C27 `snapshot_order = 0` 받아 주기 · C2 probe-world 옛 wasm 클래스 · C6 probe-event wasm 빌드 + `ci.yml` 두 줄 · C11 이벤트 변형 둘(`EmergencyTriggered` 는 비상정지 기록 경로 확인 뒤) · C16 `anchors` 별칭.
- **서버 내부(Solution · 관제)** — S11 로컬 `send` · S9 · S15 · S8(포트 이름 입양은 콘솔 확인 뒤) · F1 `FleetServer` · `RobotSupervisor` · F3 · F12 · F13 · F2 · F5 · F6 · F18 관제 시험 준비 코드 · F10 · F15(+ A15 문서 줄) · F17.
- **core · 에이전트 · 시뮬 · 도구** — C9 · C14 · C18(장치 계약 = Pulse 확인) · C21 · C22 · C25 · C26 · C29 · C7 · C12 · C20 · A3 `probe-recording-influxdb` · A2 · A5 · A6 · A11(보안) · A12 · A16 · A8 · A7.
- **좌석과 함께** — Pulse: C-D2 · F14 계약 판 사다리 · A10 카운터 드릴 옛 스키마 · C8 · A13 · A14 · C10 · C18 장치 대역 · A4 · A9 드릴 합침(드릴 창) · Lux: F8 배포 환경 변수 표시값 · 옛 링크 방향 · `anchors` · 이벤트 변형을 서버가 지울 때 `overlayTypes.test.ts` · `fleetSlice.test.ts`.
- **Master 결정** — C-D1 쓰이지 않는 장치 포트 아홉(ADR-012) · C-D3 RunBundle · A1 MPPI 주행 · 통행 격자(TASK-032) · S4 `environment-profile` · A18 InfluxDB · Grafana 컨테이너(MS-014) · C23 = A17 `REJECTION_DUPLICATE_ORDER`(ADR-034) · `CONTACTOR_OPEN_UNCONFIRMED` 를 실패로 볼지(Pulse 질문).
- **감사가 미확인으로 남긴 것** — S12 능력 object · C28 능력 어휘 · F4 가짜 포트 아홉 · S10 · F7 적재물 기한 이중 스냅샷 · A19 시더 둘 · 「로봇이 버린 관제 자체 이동 재전송」(`7620d973` · 정지 감시가 알람으로 드러내는지).

## 2A. S0 재집계 (#565 · develop `ef88bc37`)

근거 = `members/lim8603/workspace/session_logs/archive/diet_s0_{solution,fleet,core,agents}.md`(영역별 서브에이전트 · 읽기 전용) · Forge 가 계획을 바꾸는 주장은 코드로 다시 봄(아래 ✔).

- **12-12 뒤 바뀐 것** — 감사 항목은 모두 그대로 있다. 예외 = S11(`4139c6ad` 에서 끝남 · 목록에서 뺌) · F9(Pulse `bbebeadb` 로 끝남) · A10 의 드릴 파일(#565 D3 · D11).
- **분포** — Solution = 지움 6(S2 · S5 · S8 일부 · S9 · S12 · S15) · 결정 2(S4 · S10) / 관제 = 지움 14(F1 · F2 · F3 · F4 · F5 · F6 · F8 · F10 · F11 · F13 · F15 · F16 · F17 · F18) · 결정 1(F14) · 연결 1(F12) · F7 = S10 과 한 결정 / core = 지움 21(C2 · C6 · C7 · C9 · C11 · C12 · C14 · C17 · C19 · C20 · C21 · C22 · C24 · C25 · C26 · C27 · C29 일부) · Pulse 확인 3(C8 · C10 · C18) · 거절로 바꿔 지움 1(C16) · 남김 1(C28) · 결정 4(C-D1 · C-D2 · C-D3 · C23) / 에이전트 · 도구 = 지움 8(A2 · A3 · A5 · A6 · A11 · A12 · A15 · A16) · 합침 4(A4 · A7 · A8 · A9) · Pulse 확인 3(A10 · A13 · A14) · 남김 1(A19) · 결정 3(A1 · A17 = C23 · A18).
- **계획이 바뀐 것**
  - ✔ **S10 · F7** — 감사의 전제(관제가 카탈로그 기한을 읽는다)가 틀렸다: 관제는 기한 전용 메시지(`fleet.proto:594` · `serve.rs:3436`)만 읽고 카탈로그 칸 8(`fleet.proto:448`)은 읽는 곳이 없다. 감사 권고(관제가 카탈로그에서 읽게)는 동작이 바뀐다 → **카탈로그 칸 8 을 `reserved` 로 지움(동작 불변)** 을 권고 · Master 결정 목록에 넣는다.
  - ✔ **C16 `anchors`** — 별칭만 지우면 옛 이름으로 쓴 지도가 오류 없이 포트가 빈 지도로 읽힌다(`core/probe-world/src/layer.rs:59` = `default` · 모르는 칸 거절 없음) = 조용한 오류 → **별칭을 지우고 그 이름을 분명히 거절**(S1).
  - ✔ **F12 `StreamLag`** — 지울 것이 아니라 ADR-077 ⑤ 의 약속(헬스에 미발행 건수 · 가장 오래된 미발행 나이)이 `/status` 에 연결되지 않은 것 → **연결**(S2 · 결정 불필요).
  - ✔ **F1** — 감사가 놓친 소비처 둘: `tests/e2e.rs` 의 동기 시험 다섯(`FleetServer` · 약 290 줄) · `runtime.rs:62` 의 `DEFAULT_CIRCUIT_BREAKER_THRESHOLD` → 상수는 옮기고 결정성 시험은 지우지 말고 `FleetCore` 구동으로 옮긴다.
  - **C11** — `EmergencyTriggered` 를 만드는 곳이 없다 · 비상정지 기록 = `alarms.rs` `emit_alarm_transition` 의 `AlarmRaised`(Emergency) → 지움.
  - **C27** — 지울 때 Solution `fleet_client.rs` `next_sync_order` 의 `unwrap_or(0)` 를 오류로 바꾼다(0 이 실패로 굳지 않게).
  - **S12** — 능력 object 를 만드는 곳이 없다 → 지움 · 콘솔 `mergeCapabilities` 보존 분기는 Lux 에 알림.
  - **C28** — 능력 어휘 다섯은 `GET /capabilities` 와 저장 검증이 쓰고 ADR-002 · 요구사항에 이름이 있다 → 남김.
  - **A19** — 시더 둘을 합쳐도 약 50 줄 · 드릴 13 개가 지금 호출 방식을 쓴다 → 남김.
  - **A11** — 지우면 9 월 이전 등록 파일이 읽기 실패로 거절된다(드러나는 실패 · 출시 전) → 지움 · `enrollment.rs:45` 의 빈 토큰 검사는 남긴다.
  - **A15 · F15** — 은퇴한 환경 변수(`FLEET_PERSIST_PATH` 등) 거절을 지우면 그 변수가 조용히 무시된다 → **남김으로 바꾼다**(값싸고 조용한 오류를 막는 처리 · §0 「남긴다」).
  - **「로봇이 버린 관제 자체 이동 재전송」**(`7620d973` → 지금 `progress.rs:364` `watch_lost_moves`) → 남김(경로가 지워진 경우 감시에서 빠질 수 있어 무언정지를 배제 못 함).
  - **F17** — `charging.rs:1115`(사람이 충전 중 로봇을 밀어낸 일을 알림)는 안전 쪽 → Pulse 확인 전 남김.
  - **A1** — TASK-134 S20(Pulse)이 MPPI 주행 모듈 조립을 전제로 한다(감사에 없던 사실) → Master 질문에 함께. 곁가지: MS-004 Phase 3 표의 TASK-030 – 033 Planned → Done(원장과 맞춤).
- **Master 결정 목록(하나씩)** — ① C23 = A17 `REJECTION_DUPLICATE_ORDER` = **지움(Master #565 「지운다」)** — proto 값 2 `reserved`(번호 · 이름) · 별칭 두 곳 · order-sim 변환 줄 · ADR-034 개정 한 줄 · S1 계약 묶음에서 ~~② S10 · F7~~ = **결정 아님** — ADR-086 이 끝 상태를 이미 정했다(관제는 `PayloadConfig` 의 최대 노출 시간을 읽고 · 옛 기한 목록 `payloads = 9` 는 「섞인 버전이 없어질 때 걷는다」 · 노출 시간은 선언한 종류에서만) → S1 에서 관제가 기준정보에서 읽게 하고 기한 목록을 걷는다 · 선언하지 않은 종류의 주문이 기한보다 먼저 거절되는지 시험으로 확인(S0 재집계의 「동작이 바뀐다」는 ADR-086 을 놓친 판단) ③ C-D1 장치 포트 아홉(ADR-012) = **남김(Master #565 「지우지 않습니다. 다 쓰이게 되는 것들입니다」)** → 원칙으로 넓힘: **예정된 구현(ADR · 계획 문서에 차례가 잡힌 것)은 다이어트 대상이 아니다** — 같은 원칙으로 남김 = ④ C-D3 RunBundle(ADR-003 · 037 · 043 · MS-006 · 008) ⑤ A1 MPPI 주행 · 통행 격자(TASK-134 S20 이 조립 예정) ⑥ S4 `environment-profile`(ADR-070 · 드릴 `estop_latch_drill.py:120` 이 씀) ⑦ A18 InfluxDB · Grafana 컨테이너(MS-014) · ⑧ `CONTACTOR_OPEN_UNCONFIRMED` = 다이어트 항목이 아니라 안전 동작 질문(확인 못 한 컨택터 열림을 경고로 둘지 · 실패로 충전기에 남길지 · ADR-090 D9) → 다이어트에서 빼고 Pulse 설계 항목으로. **다이어트의 Master 결정은 끝**(① 지움 · ③ 남김 · 나머지는 원칙). 좌석 몫 결정(C-D2 · F14 계약 판 사다리)은 Pulse 와.

## 3. 조각과 일정

| 조각 | 내용 | 끝 게이트 | 일정 |
|---|---|---|---|
| **S0** | 남은 항목을 develop 머리 기준으로 다시 센다(감사는 12-12 기준) · 미확인 다섯 확인 · 항목마다 「지움 / 남김 / 결정」 확정 · Master 결정 일곱을 한 번에 하나씩 묻기 시작(답이 S1 – S3 에 들어간다) | 문서만 | 드릴 D1 – D11 · B172 REQ 를 낸 다음 세션 첫머리 |
| **S1** | 계약 · proto · 생성물 묶음(§2 첫 줄) — 한 번에 바꾸고 openapi · `gen:api` · `gen:api:fleet` · `gen:wasm` · 콘솔 tsc · vitest · Lux 에 알림 | Windows 서버 게이트 + 콘솔 + e2e 닿는 것 | S0 과 같은 세션 또는 다음 |
| **S2** | 서버 내부(Solution · 관제) | Windows 서버 게이트 | S1 다음 세션 |
| **S3** | core · 에이전트 · 시뮬 · 도구 + 좌석 몫 지시(Pulse · Lux 병렬) | 작업 공간 전체 + WSL 전체 · Pulse 는 RT PC 게이트 | S2 와 같은 세션 또는 다음 |
| **S4** | S0 에서 받은 Master 결정의 실행(지우기로 정한 것 · ADR 개정 함께) | 닿는 게이트 | 답이 모인 뒤 |
| **S5** | Sage 리뷰(범위 = S1 – S4 · 렌즈 = 「무리하게 지운 것」 · 남겨야 할 처리를 지우지 않았나) → 처리 → WSL 전체 게이트 → 푸시 | 리뷰 처리 · WSL | 마지막 · 그 뒤 300 대 판(TASK-220) |

- 순서 근거: 드릴은 S21 – S24 의 동작을 보는 자리라 그 사이 대량 삭제를 섞지 않는다 · 300 대 기준선은 정리된 코드에서 잰다 · 공개 전 점검(TASK-256) 전에 정리가 끝나야 공개 코드가 가볍다.
- 측정 · 드릴 창 동안은 `.rs` 를 쓰지 않는다(진입점 규칙) — 조각은 창 밖에서.
- 조각 크기가 세션 하나를 넘으면 쪼개고 번호를 다시 매긴다(위생 H11).

## 3A. S4 계획 (#578 · 다음 세션 착수 · 문서만)

- **목표** — 공개 전 최소선(TASK-256 §5B)의 계약 몫을 한 묶음으로: 관제 ↔ 로봇 계약 판을 **사다리 없는 한 판**으로 접는다. 원칙 = 공개 전까지는 판을 올릴 때 사다리(기능별 상수 · 관제 관문)를 쌓지 않고 `ACCEPTED_CONTRACTS` = 최신 하나(출시된 로봇 없음 · Pulse #576 확인 = 출시 바닥 뒤 모든 로봇 · robot-sim 이 7). 다른 판 거절은 남긴다(§4 조용한 오류 막기).
- **① 계약 판 접기(C-D2 · F14)** — `ports/probe-fleet-interface/src/handover.rs` 의 `DOORS_CONTRACT` – `SPEED_CAP_CONTRACT` 다섯을 지우고 `CONTRACT_VERSION` 하나 · `ACCEPTED_CONTRACTS` = 그 하나. 관제 관문 지움 = `readiness.rs` 판 검사 · `traffic.rs` `drives_by_release` · `speed_cap.rs` 판 검사 · `alarms.rs` 판 갈래(약 105 참조 · 20 파일 · 대부분 시험). 로봇 `servers/robot/src/fleet_link.rs` = 상수 이름만(Pulse).
- **② 조건 = conduit 대역 로봇(`plugins/adapters/interfaces/probe-fleet-interface-conduit/src/lib.rs` · 모델 `conduit-stand-in` · 지금 판 2)이 최신 판을 알리고 그 판의 모든 것을 받는다** — 지금 `Release` · `SpeedCap` 끼어들기를 「not taken by this robot」으로 거절(`:1286-1287`) → 경로를 달리지 않으므로 받고 응답만(속도 상한은 상태에 되비춤) · 문 있는 배차에서 관제가 문 보고를 기다려 멈추지 않는지 · 재합류 · 링크 보고(판 6) 칸이 비어도 관제가 「보고 없음」으로 바르게 읽는지. 빨간 시험 먼저(대역 로봇이 판 7 을 알렸을 때 관제 통합 시험이 무엇이 깨지는지부터 센다). 대역 로봇을 쓰는 곳 = 관제 통합 시험(demo_world · held_missions · witness · `wait_bench`) · 드릴 `fleet_bench_scene.py` · `seed_reference.py`. **〔#580 교차 검토 F3 정정〕** 대역 로봇(`conduit-robot`)을 실제로 띄우는 드릴은 `deploy/drills/r8_redundancy.py` 뿐이다(`fleet_bench_scene.py` · `seed_reference.py` 의 `stand_in` 은 모델 id 자리표시자) → 확인 드릴 = r8.
- **③ 같은 한 판에 넣을 계약 칸(공개 전 · 계약 모양)** — TASK-261(로봇 상태에 남은 허가 노드 · `TASK-261.md:25-26`) · TASK-134 S18(거리 기준 해제) · TASK-144(`Pose.z` · `map_id`). 모양만 넣고 동작은 각 Task. 칸마다 「옛 쪽이 모르면」이 아니라 「모든 쪽이 같은 판」이므로 칸의 뜻 · 기본값만 정한다. 이 셋의 설계가 S4 안에 끝나지 않으면 ①② 를 먼저 merge 하고 판을 한 번 더 올린다(공개 전이므로 사다리 없이).
- **④ A8 토큰 검사기** — 공용 `Claims` 에 `iat`(있으면 정수)를 넣어 시뮬 둘을 관제와 같은 엄격함으로 → 한 곳(`core/probe-auth` 또는 관제와 시뮬이 함께 쓰는 자리)으로. 거절 쪽으로만 바뀐다(교차 검토 E).
- **⑤ 곁가지** — `RobotTaskEvent::progress()` 소비 0(묶음 D 보고) · 지울지 판정.
- **검증(Master #578 · 묶음 끝에 한 번)** — 조각마다 닿은 크레이트 clippy · 단위 시험만 · 끝에 Windows 서버 게이트 + WSL 전체 한 번 · 대역 로봇을 쓰는 드릴(`fleet_bench_scene`)은 같은 창에 한 번.
- **위임 권고** — ①② = 관제 · conduit 묶음 하나(Sonnet · 판정 경로가 겹쳐 나누지 않음) · 교차 검토 = Fable(안전: 문 · 해제 창 · 속도 상한) · ③ 계약 모양 = Forge 설계 → Sage 리뷰 · ④ = Sonnet · 로봇 쪽 상수 이름 = Pulse.

## 4. 확인

- 조각마다 동작 불변: 지운 것은 소비처 0 을 grep 이 아니라 컴파일 · 시험으로 확인(`cargo check --workspace --all-targets`) · wasm 커널 크레이트(`probe-world` · `probe-math` · `probe-event`)를 고치면 `gen:wasm` 을 같은 커밋에(훅이 막는다).
- 마지막에 줄 수 분포(크레이트별)를 세어 §5 에.

## 5. 기록

- #563 — 등재(Master 「응 새 TASK로 등재하고 스캐쥴 잡아줘」) · 1 차 몫 정리 = §1.
- #570 — **S1 구현(브랜치 `forge/task262-s1` · 기준 develop `02ea0117`)** · Master 「응 S1 시작해」. 묶음 A `e10eec8b`(C24 · C17 · C19 · C23 · C27 · C16 — C23 옛 이름 행 = 관제 DB 다섯 곳 0 건 · `anchors` 지도 = 저장소 · DB 0 건 확인) · 묶음 B `df8bf178`(C11 · C2 · C6) → **C6 · C2 되돌림 `bf80280d`(Master #570 · ADR-112 — WASM 은 콘솔과 서버가 같은 판정을 하려고 둔 것)** · C11 만 남김 · S10+F7 `4af16d4a`(관제가 노출 시간을 카탈로그에서 · 기한 목록 걷음 · ADR-086 끝 상태) · S2+F11 · S5+F16 · S15 `ce553dae`(티켓 · 세션 필수 · 저장소 안 송신자 전수 확인 = 관제 · Solution · 대역 관제뿐) · 교차 검토(Fable) 반영 `917c3855`. 위임 = 묶음 A · B · S10 · S2/S5 = 서브에이전트(Sonnet) · S10 교차 검토 = Fable · 검수 = Forge 가 diff · DB 직접. 줄 수(되돌림 뒤 · 생성물 제외 · 시험 포함) = proto −45 · core −28 · Solution −198 · 에이전트 −14 · order-sim −5 · 포트 −8 · 관제 +57(시험에 세션 · 티켓을 붙인 몫이 지운 줄보다 큼). 남은 몫 = 콘솔 로캘의 지운 이벤트 키 셋(Lux) · `sw_update_signals.hold_ticket` NOT NULL 마이그레이션(S2) · `WorldModel` 질의 메서드(`probe-tests` 만 씀 · S3) · 교차 검토 F1(새 Solution ↔ 옛 관제 = 계약 판 사다리 F14 · Pulse) · F5(두 솔루션이 같은 종류 이름 · 전보다 나빠지지 않음).
- #574 — **S2 서버 내부**(통합 브랜치 `forge/task262-s2` · develop `7dbee490` 에서 · Master 「S2 진행하자」). 위임 = Sonnet 셋 병렬 · 작업 트리 셋 · 교차 검토 셋(Fable · Sonnet · Fable · 원자료만) → 처리 = Sonnet → 검수 Forge.
  - **Solution**: `hold_ticket` NOT NULL = 마이그레이션 0014(세 DB NULL 0 · 옛 시험 DB `probe_solution_t207s5a_test` 는 마이그레이션 9 에 티켓 없는 행 22 = 적용하면 드러나며 실패 · 지우지 않음) · S8(a) 포트 `pose` · `offset` 제거 갈래 지움(그대로 저장 · 승격 `PORT_KEYS` 가 막음 · 단언 추가) · S8(b) `{placement}-{P}` 입양 지움(세 DB 0 · 이름 충돌 `-2` 갈래는 참조 없는 같은 id 포트에서 아직 닿아 남김 · 시험 추가) · S8(c) 남김 · **S9 = 남김으로 바꿈**(ADR-067 결정 1 · 4 가 422 를 명시 · S0 재집계가 놓침 · 지운 커밋을 되돌림 `7fce15ad`) · S12 object 항목 422(몇 번째 항목인지 문구 · HTTP 시험).
  - **관제 시험**: F1 `FleetServer` · `RobotSupervisor` · `dispatch_answer` 지움 · 결정성 · e2e 동기 시험 다섯은 `tests/common/sync_fleet.rs` 의 `FleetCore` 구동으로(이름 · 단언 그대로) · 지운 `server.rs` 단위 시험 중 재배정 · 능력 없음 · 오프라인 시나리오도 `SyncFleet` 으로 · `FleetCore::plan_route` 지움(운영 호출자 0 · 문서 이름 없음) · F18 · F2 · F5 · F6 공통 도우미 `tests/common`(시험 DB 주소 검사가 가장 엄격한 판으로 통일).
  - **관제 코드**: F3 · F13(넷 + 따라 죽은 하나 · `returned_to_automatic` 남김) · F4(가짜 포트 아홉의 같은 메서드 = 매크로) · **F8 = 거절로 바꿈**(옛 환경 변수 `FLEET_STOP_UNSTARTED` · `FLEET_RESTART_QUARANTINE` 가 설정돼 있으면 기동 거절 · 무시하면 hold 가 말없이 cancel · `QuarantineFrom::Deployment` 지움) · F10(0012 이전 리스 스키마 갈래 · 관제는 리스를 먼저 잡고 마이그레이션하므로 9 월 드릴 DB `probe_fleet_votes`(0006)를 Forge 가 관제 마이그레이터로 0023 까지 올린 뒤) · **F12 = 연결**(`/status` 에 `unsent_order_events` · `oldest_unsent_order_event_age_ms` · 첫 측정 전 · 원장 대기 · 측정 실패 · 대기 서버 · 스트림 없음 = `null`) · F17 넷(옛 rewind 이름 · `compat` 표 이전 원장 · 옛 행 시험 둘 · **충전 중 `PoseTolerance` 를 밀려남으로 읽던 갈래** = Pulse 경로 추적: 지금 로봇은 `MovedOff` · 10-10 두 커밋 사이 빌드만 · 지운 뒤 같은 입력은 충전 실패 알람). 남김 = F15 · `watch_lost_moves` · `returned_to_automatic`.
  - **교차 검토가 드러낸 무언정지**: 0011 이하 원장을 새 바이너리가 열면 리스 문장이 스키마 오류로 실패해 debug 한 줄 · standby 로 무한 대기 → 처음 한 번 `error!` + `/status` = `standby_incompatible`(빨간 시험) · `try_take_lease` 에 설계 제약 한 줄(리스 문장은 이전 판 스키마에서도 돌아야 한다).
  - 게이트 @`bb33629a`: Windows fmt · clippy 둘 · Solution 810 · 에이전트 195 · 관제 1,513 · tsc · eslint · vitest 966 · probe-system 48 = 실패 0 · WSL 전체(같은 머리 · 작업 공간 5,597 · Solution 810 · 에이전트 199 · 관제 1,513 · vitest 966 · wasm clippy · wasm-pack) = 실패 0. 콘솔 몫 = Lux(🖌 칸 · 로캘 `deployment` · `/status` 새 칸 표시 · `mergeCapabilities` 죽은 갈래 · `standby_incompatible` 문구).
- #578 — **S3 core · 에이전트 · 시뮬 · 도구 + 좌석 몫**(통합 브랜치 `forge/task262-s3` · develop `e9d61e85` 에서 · develop merge `52040118`). 위임 = 묶음 둘 Sonnet 병렬 · 작업 트리 둘 · 교차 검토 둘 Fable(원자료만) · Pulse 몫 = Pulse #576.
  - **묶음 D core · ports**: C7 = 저장된 world pack(Solution DB 여섯) · 픽스처 · 시드의 옛 `direction` 0 → 펼치기를 지우고 `direction` 을 이름으로 거절(무시하면 양방향이 한 방향으로 읽힘 · 빨간 시험 · `gen:wasm`) · C12 시험 world pack 하나(`probe-tests/src/fixtures.rs`) · **C14 = 남김**(ADR-002 #083 개정 결정 2 = `parameters` 는 정량 속성 채널 · AB-2 예정 · S0 재집계가 놓친 둘째 ADR) · C20 · C21(`localized` 필수 · JSON 읽기는 시험뿐) · C22 · C25 · C26 · C29 일부. 교차 검토 = 높음 0 · 새 링크 읽기 = 직접 읽기와 같은 결과 · 실수 비트 같음 · 관제 DB 다섯도 옛 `direction` 0.
  - **묶음 E 에이전트 · 도구**: A3 InfluxDB 기록 크레이트(`reqwest` 계열 빠짐) · A5 · A6 · A7(`ManagedEntry::new`) · A12 · A16 둘 · **A11** = 토큰 칸 없는 등록 파일은 「알 수 없는 주인」 · 빈 토큰 파일도 증명 없이 재등록되던 구멍을 함께 막음(빨간 시험 둘 · 교차 검토가 `enroll` 갈래 전수로 증명 없는 길 0 확인 · ADR-047 Amendment 2 문장 고침). 남김 = A2(TASK-244 「다음 분리 때」) · A16 의 robot-sim `rumqttd`(시험 도우미가 씀). **A8 = 합치지 않음**(관제 `ws_auth` 만 `iat` 를 정수로 검사 · 보안 결함 아님 · 공용 `Claims` 에 `iat` 를 넣고 합치는 길 = S4 후보).
  - **Pulse 몫**: C10 · C18 지움 · A13 `#[cfg(test)]` · C8 = 표를 지우고 실제 링크 경로에서 모드 · 운행 낱말 대조 시험 · A14 남김(RT PC 데이터 계층) · A4 · A9 드릴 도우미 `drill_common.py`(약 −178 줄) · **A10 = 남김**(옛 형태 로봇 저장소가 실제로 있음: 메인 checkout robot-sim 스키마 3 = 2,365 · 비운 뒤 업그레이드 단계 + 드릴 너그러움을 함께 걷는 길) · **C-D2 · F14 = 접을 수 있음 · S4 로**(조건 = conduit 대역 로봇이 계약 7 을 알리고 문 · 해제 창 · 재합류 · 속도 상한을 받는지 확인). 드릴 창(Pulse 머리 `194f4a7c`) = r10b 13/13 · r11 16/16 · r11b 17/17 · r11c 34/34 · door 장면 1 – 5 · link_loss 장면 1 – 5 PASS · **r8 미실행**(관제 설치본을 고르지 않은 실행 중 Solution 이 필요 → 다음 세션 되돌릴 수 있는 준비).
  - 게이트 @`d7d68424`: Windows 전체 = 실패 1(Solution 1 · Postgres `too many clients` · 두 게이트 동시 · 단독 통과) · 나머지 fmt · clippy 셋 · 에이전트 196 · 관제 1,513 · 작업 공간 5,549 · tsc · eslint · vitest 969 통과. WSL 전체 = clippy 빨강(묶음 E 의 리눅스 전용 시험 `oom.rs` 의 안 쓰는 import → `c1b99d57` 뒤 통과) · Solution 5(`too many clients` · 단독 통과) · 작업 공간 5,561/1 = `counters::tests::the_writer_reports_committed_values_that_changed`(머리 1/25 · develop 0/30 · S3 가 닿지 않는 파일 · 드문 경합 → Pulse) · 관제 1,513 · 에이전트 200 · vitest 969 · wasm clippy · wasm-pack 통과.
  - 줄 수(develop `06fe5f32` → `52040118` · 생성물 · 문서 · `Cargo.lock` 제외 · Lux S2 콘솔 몫 포함) = 88 파일 +922 / −2,707.
  - S4 로 넘긴 것 = C-D2 · F14 계약 판 접기(공개 전 최소선 · TASK-256 §5B · 한 판으로) · A8 · `RobotTaskEvent::progress()` 소비 0(묶음 D 보고).
- #580 — **S4 · S5 · Done.** S4 = 판 접기 · 대역 로봇 `b8520fdb` · ADR-113 새 칸 `bdd76a3e`(설계 = Fable 초안 → Sage REQ-209 · 210 두 번 · 12 건 반영) · 교차 검토 처리 `77e9a242` – `c247e138` · A8 `bc408a1e` · ⑤ `832e52d0` · `e15d7cf8` → merge `91483e1e`. S5 = Sage REQ-211 `review_2026-12-20_003.md`(높음 3 · R1 = 모드 없는 프레임이 `Automatic` 으로 읽히던 안전 결함 · TASK-203 S1 부터) → 서버 `406f1933` – `ace319b8` merge `0d1dabb3` · Lux R3 merge `998dceb5`. 위임 = 구현 Sonnet 다섯 번 · 교차 검토 Fable 넷 · 설계 초안 Fable 하나 · 검수 = Forge 가 diff · 코드 직접. 줄 수(생성물 · `.cowork` 제외 · 시험 포함) — S4 = 계약 칸 · 시험을 더해 늘었다: 관제 +762 / −481 · conduit +685 / −48 · 포트 +346 / −84 · `core/probe-auth` +321 · 로봇 +159 / −26 · vda5050 +67 / −6 · order-sim +43 / −45 · robot-sim +37 / −36 · Solution +11 / −35 · S5 = 관제 +253 / −76 · 콘솔 +215 / −20(Lux) · Solution +37 / −3 · conduit +37 / −8 · world +26 / −4 · 로봇 +13 / −17. 게이트 = Windows Rust(S4 `832e52d0` 5,576/0 · S5 5,581/0 + 소켓 소진 1) · WSL 전체(`e15d7cf8` 5,590/0 · develop S5 뒤 5,595/0 · vitest 981) · r8 30/30 × 2(판 7 몫은 B148 때문에 드릴에서 안 닿음 · 통합 시험이 지킴). 남김 = B175 · TASK-261 복원 해시 · 판 7 로봇에 안 닿는 교통 일시정지 갈래(판을 알리지 않는 로봇의 길). 세션 로그 = session_2026-12-20_001.md.
