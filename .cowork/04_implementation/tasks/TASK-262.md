# TASK-262 — 코드 다이어트 2 차 (죽은 코드 · 중복 · 출시 전 호환 경로 · 드문 순서 처리 정리)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#563)** — 착수 = 드릴 D1 – D11 · B172 리뷰 다시 올리기 뒤 · 300 대 판(TASK-220) 전 · 1 차 몫(#558 – #563 merge)은 §1 |
| Milestone | MS-001 · MS-003 · MS-005 (가로지름 · 동작 불변 정리) |
| Intent | INT-001 ~ INT-007 |
| 담당 | Forge(서버 · core · 계약 · 도구) + Pulse(로봇 쪽 몫) + Lux(콘솔 알림 · 생성물 뒤 확인) + Sage(리뷰) |
| 근거 | Master #558 다이어트 기준 · Master #563 「다이어트 세션은 정식으로 다시 진행해야겠네?」 → 「응 새 TASK로 등재하고 스캐쥴 잡아줘」 |
| 입력 | 처리 목록 `members/lim8603/workspace/diet_triage_561.md`(§#563 재검토 포함) · 감사 넷 `diet_audit_{solution,fleet,core,agent_plugins_tools}.md`(같은 폴더 · 2026-12-12 코드 기준) |

## 0. 기준 (Master #558)

- **지운다** — 죽은 코드 · 중복 · 출시 전 호환 경로(배포된 곳 없음 · ADR-091 D1″) · 리뷰로 자란 드문 순서 처리 중 「드물고 · 드러나고 · 사람이 바로잡을 수 있는」 것(분류 = 메모리 review-triage).
- **남긴다** — 조용한 오류 · 안전 · 오더 유실 · 되돌릴 수 없는 일을 막는 처리.
- **묻는다** — ADR · 받아들인 결정을 뒤집는 것은 Master 에게 하나씩(§3 S0).
- **방식** — 서브에이전트에게 묶음째 맡기지 않는다(#558 · #561 에 사용량 한도로 반쯤 옮긴 코드가 남았다). Forge 가 조각마다 「게이트 → 커밋」 · 좌석 몫은 📨 · 🖌 칸으로.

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

## 4. 확인

- 조각마다 동작 불변: 지운 것은 소비처 0 을 grep 이 아니라 컴파일 · 시험으로 확인(`cargo check --workspace --all-targets`) · wasm 커널 크레이트(`probe-world` · `probe-math` · `probe-event`)를 고치면 `gen:wasm` 을 같은 커밋에(훅이 막는다).
- 마지막에 줄 수 분포(크레이트별)를 세어 §5 에.

## 5. 기록

- #563 — 등재(Master 「응 새 TASK로 등재하고 스캐쥴 잡아줘」) · 1 차 몫 정리 = §1.
