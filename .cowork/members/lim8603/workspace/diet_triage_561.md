# 코드 다이어트 처리 목록 — Forge #561 (2026-12-12)

> **#563 에 TASK-262 로 등재** — 남은 항목 · 조각 · 일정의 정본은 [TASK-262.md](../../../04_implementation/tasks/TASK-262.md). 이 파일은 입력(감사 번호 · 재검토 기록)으로 남는다.

근거 = 감사 넷(`diet_audit_solution.md` · `diet_audit_fleet.md` · `diet_audit_core.md` · `diet_audit_agent_plugins_tools.md`, 같은 폴더). 항목 번호는 각 감사 보고의 표 번호다(`S#` = Solution · `F#` = 관제 · `C#` = core · `A#` = 에이전트/플러그인/도구).

기준(Master #558): 죽은 코드 · 중복 · 출시 전 호환 경로(배포된 곳 없음 · ADR-091 D1″) · 리뷰로 자란 드문 순서 처리 중 「드물고 · 드러나고 · 사람이 바로잡을 수 있는」 것은 지운다. 조용한 오류 · 안전 · 오더 유실 · 되돌릴 수 없는 것을 막는 처리는 남긴다. ADR · 받아들인 결정을 뒤집거나 다른 좌석(Pulse = `servers/robot` · `core/probe-runtime` · `core/probe-robot` · 장치 · 드라이버 / Lux = `client/` 의 화면 코드)을 바꿔야 하는 것은 오늘 하지 않는다.

## 오늘 처리 — 묶음 1: 서버(Solution · 관제 · proto)

- S1 `seed_release` 사본 다섯 → `common` · S6 `seed_robot` 사본 셋 → `common` · S11 로컬 `send` 여섯 → `common::send` · S7 `spawn_agent` 는 본문이 같은 것만 합친다.
- S3 `fleet_client` 의 쓰이지 않는 래퍼 둘 · S13 dev-dependencies 다섯 줄 · S14 시험만 쓰는 운영 함수 둘.
- S2 + F11 티켓 없는 업데이트 신호(양쪽 함께 · `correlation_id` 필수 · `Option<Uuid>` → `Uuid` · 마이그레이션은 손대지 않음).
- S5 + F16 세션 없는 플릿(양쪽 함께 · 대역 플릿 `stand_in_fleet.rs` 의 `Sessions::Unknown` 포함).
- S9 `reject_world_pack_hash` · S15 에이전트 옵션 · id 이전 봐주기 · S8 은퇴 필드 거절(포트 이름 입양은 콘솔이 지금도 그 이름을 만드는지 확인한 뒤에만 · 모르면 남김).
- F1 `FleetServer` · `RobotSupervisor`(결정성 시험을 `FleetCore` 로 옮긴 뒤) · F3 `examples/serve.rs` · F12 `StreamLag`(지우기 · 측정 로그는 남김) · F13 쓰는 곳 없는 pub(단 `returned_to_automatic` 은 결정 대기라 남김).
- F2 · F5 · F6 · F18 관제 시험 준비 코드 → `tests/common`.
- F10 `ttl_ms` 없는 원장용 SQL 두 벌 · F15 은퇴한 환경 변수 거절(+ `deploy/README.md` · `.env.example` 줄 = A15) · F17 옛 행 · 옛 파일 읽기.
- C27 `snapshot_order = 0` 받아 주기 · C24 `SubmitOrderRequest` 12 · 13 `reserved` · C17 `StageCommand.download_url` `reserved` + 에이전트 거절 분기 · C19 `common.proto` 의 쓰이지 않는 메시지.
- 생성물: openapi 재생성 · `gen:api` · `gen:api:fleet`(필요하면).

## 오늘 처리 — 묶음 2: core · ports · 에이전트 · 시뮬 · 도구

- C1 `core/probe-filter` 크레이트(문서 목록 손질 포함) · C3 `odometry.rs` · C4 alarm 의 쓰이지 않는 만료 · 통계 · 일괄 API · C5 `geometry.rs` · C9 event_log 메서드 · C14 `Capabilities.parameters` · C15 · C18(`ports/probe-device/src/types.rs` 는 장치 계약이라 **Pulse 확인 전 남김**) · C21 · C22 · C25 · C26 · C29.
- C2 probe-world 옛 wasm 클래스(콘솔이 쓰는 곡선 함수 · `driveLimits` 는 남김 · `gen:wasm` 으로 생성물 다시 · 콘솔 tsc · vitest).
- C6 probe-event wasm 빌드 + `ci.yml` 두 줄(이번 푸시에 CI 를 돌린다).
- C7 `LegacyDirection` 옛 양방향 링크 읽기 · C16 `anchors` 별칭(콘솔 `overlayTypes.test.ts` 는 Lux 에 알림만) · C12 probe-tests 준비 코드 합침 · C20.
- C11 이벤트 변형 중 `InstructionDownloaded` · `InstructionStepReported` 만(`EmergencyTriggered` 는 비상정지 기록 경로 확인 전 남김 · 콘솔 `fleetSlice.test.ts` 는 Lux 에 알림).
- A3 `probe-recording-influxdb` 크레이트(CON-004 개정 #543 으로 정함) · A2 `fleet_core_split.py`(git 이 기억한다) · A5 `purge-test-data.mjs`(README 줄 함께) · A6 에이전트 examples 둘 · A11 등록 파일의 토큰 이전 이행 경로(보안) · A12 `health.rs` 죽은 코드 · A16 의존성 세 줄 · A8 order-sim · robot-sim 의 토큰 검사기 · CORS 사본 합침 · A7 에이전트 시험 생성자.

## #563 재검토 (2026-12-14 · 브랜치 `forge/diet-2`)

- **끝남(검증 · 커밋)**: C1 · C3 · C5 · C15(#561 커밋 옮김 · 문서 목록 셋 손질) · C4(`33ee738a`) · probe-math wasm 해시(`a4a959a8`) · 묶음 1 의 S3(`fleet_client` 래퍼 둘) · S13(dev-dependencies 다섯) · S14(시험만 쓰던 `layout_svg` · `is_axis_aligned`) · S1 · S6 일부(`seed_release` · `seed_robot` · `seed_host_release` 를 `common` 으로 · 쓰는 시험 일곱).
- **#561 WIP 에서 되돌린 것**: S7 `agent_enrollment.rs` 의 `spawn_agent` · `candidate` · `ROUND` — `agent_discovery.rs` 의 것과 본문이 달라 합치지 않는다(기준 그대로).
- **아직 안 함(다음 세션 · 순서대로)**: 묶음 1 나머지 = S11 로컬 `send` · S2 + F11 · S5 + F16 · S9 · S15 · S8 · F1 · F3 · F12 · F13 · F2 · F5 · F6 · F18 · F10 · F15 · F17 · C27 · C24 · C17 · C19 · 생성물. 묶음 2 나머지 = C9 · C14 · C18 · C21 · C22 · C25 · C26 · C29 · C2 · C6 · C7 · C16 · C12 · C20 · C11 · A 줄 전부. 계약 · proto 를 바꾸는 것(S2 + F11 · S5 + F16 · C24 · C17 · C19 · C2 · C6)은 한 묶음으로 모아 생성물과 콘솔 tsc · vitest 를 한 번에.

## 2 차 다이어트로 넘김(S24 리뷰 · 드릴 뒤)

- 결정 필요(Master · ADR): C-D1 쓰이지 않는 장치 포트 아홉(ADR-012) · C-D3 RunBundle · A1 MPPI 주행 · 통행 격자(TASK-032 Planned) · S4 `environment-profile` 엔드포인트 · A18 InfluxDB · Grafana 컨테이너(MS-014) · C23 = A17 `REJECTION_DUPLICATE_ORDER`(ADR-034 #225 개정이 일부러 남김 · 출시 전이라 옛 관제는 없다 → 지우자고 Master 에게).
- 다른 좌석과 함께: C-D2 · F14 계약 판 사다리(Pulse · ADR-088 등) · F8 배포 환경 변수 둘(Lux 표시값) · S10 · F7 적재물 기한 이중 스냅샷(관제가 카탈로그에서 읽게 바꾸는 재구성) · A10 카운터 드릴 옛 스키마(Pulse sqlite 업그레이드 단계) · C8 `robot_fleet_axes.rs`(Pulse) · A13 · A14(Pulse 확인) · C10 · C18 장치 대역(Pulse).
- 실행해야 확인되는 도구: A4 · A9 드릴 합침(드릴 창에서) · A19 시더 둘.
- 감사가 미확인으로 남긴 것: S12 능력 object · C28 능력 어휘 · F4 가짜 포트 아홉 · S8 의 포트 입양 · 종류 3 후보 F 「로봇이 버린 관제 자체 이동 재전송」(7620d9736 · 정지 감시가 알람으로 드러내는지 확인).
