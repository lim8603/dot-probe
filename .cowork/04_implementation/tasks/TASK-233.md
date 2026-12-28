# TASK-233 — 관제가 로봇을 불변 id 로 페어링한다 (시리얼은 표시)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#592)** — S0 – S4 끝 · merge `eb4719389`(S1 – S3) · `42024d0a0`(리뷰 고침 · 드릴) · 드릴 통과 · 게이트 초록 |
| 담당 | Forge + Lux + Sage |
| Milestone | MS-005 · MS-008 |
| Intent | INT-002 · INT-007 |
| 유래 | ADR 상식 점검 2026-10-24 067–100 ⑤(`design_notes/adr_sanity_2026-10-24.md`) — ADR-068 Am.2 D11 「로봇을 가리키는 이름 = `serial_number`」 · 메모리 원칙 「식별은 불변 id · 이름은 표시」 · ADR-073 · ADR-091 은 같은 이유로 시리얼 키를 버렸다 |
| 관련 | ADR-068 Am.2 D11 · ADR-091 · ADR-039 · `servers/fleet/src/serve.rs` 로스터 조인(「the join key」) · `fleet_core.rs` 고정 임무 `pinned` · `servers/solution/src/fleet_client.rs` · `proto/fleet_signal.proto` `robot_serial` |

## 1. 결함

- 관제는 Solution 이 보낸 로스터의 인스턴스 id 를 버리고 **시리얼로 조인**한다. 시리얼은 Solution 에서 `PUT /robot-instances/{id}` 로 고칠 수 있는 표시 값이다.
- 시리얼을 고치면 그 시리얼에 묶인 것(진행 중 고정 임무 · SW 업데이트 신호 · 관제 쪽 로봇 상태의 이름)이 알림 없이 떨어진다.
- #350 임시 보완 = 시리얼을 고치는 `PUT` 이 같은 트랜잭션에서 그 로봇의 운영 오버라이드 행을 옮긴다(`d6cb068a`). 오버라이드만 막았다.

## 2. 설계 (S0 · #587 · develop `f2aa2198`)

한 문장 = **관제 · Solution · 콘솔이 로봇을 묶는 열쇠는 `robot_instances.id` 하나이고, 시리얼은 사람이 읽는 이름과 상위 주문 입구에서 한 번 푸는 이름으로만 쓴다.** 근거 = ADR-073 · ADR-091(시리얼 = 고칠 수 있는 표시 값) · 로봇이 아는 식별자도 `ROBOT_ID`(= `robot_instances.id`) 하나.

### 2.1 지금 코드가 시리얼을 열쇠로 쓰는 자리

| 자리 | 지금 | 바꾼 뒤 |
|---|---|---|
| 관제 로스터 선언 묶음(능력 · 설정 · 크기 · 윤곽 · 모델 · 운반 사실) `runtime.rs` `apply_robot_roster` · `rebuild_declared` · `rebuild_settings` · `payload_facts` | 시리얼 → 값 | 로봇 id → 값 |
| 관제 세션의 이름 `session.rs` `with_serial_number` · `RobotActorHandle.serial_number` | 등록할 때 한 번 정해지고 다시 바뀌지 않음 | 표시 이름 · 로스터가 올 때마다 갱신 |
| 로스터 필수 칸 `serve.rs` `roster_from_configs` | 시리얼 필수(「the join key」) · id 는 틀려도 받음 | id 필수(UUID 아니면 거절) · 시리얼은 이름 |
| 로스터 해시 `fleet_client.rs` `roster_hash` | 시리얼 포함 · id 없음 | id 도 포함(없으면 id 만 바뀐 로스터가 「같음」으로 버려진다) |
| 운영 오버라이드 `solution_overrides.object_id`(kind = robot) · 관제 `robot_in_service` · `serve.rs` 프레임 `enabled` | 시리얼 | 로봇 id |
| SW 업데이트 준비 · 결과 `RobotReadyForUpdate` · `SoftwareUpdateInstalled` · `SoftwareUpdateSettled` · 임무 `source.robot` | 시리얼 | 로봇 id. 관제는 `task_robot[hold]` 로 로봇을 이미 알므로 `source.robot` 은 이름으로만 남는다 |
| 콘솔 = 오버라이드 스위치(`FleetMap.tsx`) · 시드 자세(`useSeedPoses.ts`) · 로봇 종류 표(`FleetView.tsx`) · 기준정보 링크(`RobotInstancePanel.tsx`) | 시리얼 | 로봇 id(conduit 로봇의 프레임 `robot_id` 는 이미 `robot_instances.id`) |
| 상위 주문 · 콘솔 주문의 로봇 지정(`order.proto` `robot` · `POST /orders` `robot` · `robots`) | 시리얼 | **그대로 시리얼** — 접수 때 `resolve_robot` 이 한 번 풀고, 그 뒤 묶음(`mission_robot` · `named_missions`)은 이미 id |

열쇠가 아닌 자리(그대로 둠) = 알람 · 임무 이름 · 로그 · 이력(`sw_update_signals.robot_serial` = 그때의 이름) · 배터리 등 부품의 `serial` · 운반물 시리얼. 관제 원장의 로봇 칸은 이미 모두 uuid 다.

### 2.2 지금 동작의 결함 (정적 확인 · 실행 확인은 S1 · S2 의 빨간 시험)

연결된 로봇의 시리얼을 고치면 Solution 은 새 시리얼로 로스터를 다시 보낸다. 관제는 id 가 이미 등록돼 있어 다시 등록하지 않고(`unconnected_channels`), 세션은 옛 시리얼을 쥔 채라 새 선언을 찾지 못한다. 관제를 다시 켤 때까지:

1. **수리로 내려 둔 로봇이 업무에 복귀할 수 있다** — #350 이 오버라이드 행을 새 시리얼로 옮기지만 관제 세션은 옛 시리얼로 찾는다. 행을 옮긴 뒤 다음 오버라이드 전달부터 「꺼짐 없음 = 사용 중」으로 읽힌다. 즉 #350 임시 보완은 돌고 있는 관제에서는 성립하지 않는다.
2. **로봇 설정이 빈 값으로 나간다** — `send_settings` 가 선언을 못 찾으면 빈 설정을 보낸다(경로 이탈 한도 · 주행 프로파일이 로봇 자체 값으로 돌아감).
3. **윤곽 · 크기 · 모델 선언이 빠진다** — 간섭 노드 쌍 · 경로망 밖 판정 · 대기 자리 판정이 그 로봇만 선언 없는 로봇처럼 돈다. 운반물 적합 판정은 「판정 안 함 = 나른다」가 된다.
4. 새 시리얼로 지정한 주문은 `UnknownRobot` 으로 거절된다(조용하지는 않음).

1 – 3 을 알리는 알람은 코드에서 찾지 못했다. 고치는 길은 이 Task(열쇠 = id)이고 따로 땜질하지 않는다. merge `eb4719389` 앞의 판에서는 임무 중이거나 내려 둔 로봇의 시리얼을 고치지 않는다(고쳤으면 관제를 다시 켠다).

### 2.3 결정 (AI · #587)

- **계약은 옆에 더하지 않고 바꾼다** — `robot_serial` 칸을 `reserved` 로 닫고 `robot_id` 를 새 번호로 둔다. 섞인 버전 판은 두지 않는다. 원안(「옆에 `robot_id` · 섞인 버전 한 판」)은 #578 결정(출시 전 호환 경로는 지운다 · 계약을 깨는 변경은 공개 전)으로 대신한다. 틀리면 드는 비용 = 관제와 Solution 을 따로 올린 곳에서 업데이트 신호가 거절됨. conduit 계약 판 7 은 건드리지 않는다.
- **시리얼로 지정하는 주문 입구는 남긴다** — 상위 시스템이 아는 이름은 시리얼뿐이다. 이름을 고친 뒤 옛 이름으로 온 주문은 `UnknownRobot` 으로 거절한다(다른 로봇으로 돌리지 않음 · 지금 규칙 그대로).
- **오버라이드 쓰기는 있는 로봇만 받는다** — kind = robot 의 `object_id` 는 `robot_instances` 에 있는 id 여야 하고 아니면 422. 관제는 UUID 가 아닌 로봇 행이 하나라도 있으면 그 묶음을 통째로 거절한다(행만 버리면 Solution 이 전달 완료로 기록하는데 꺼 둔 로봇은 계속 일한다 · Sage 2026-12-22 001 R1).
- **마이그레이션** — `solution_overrides` 의 robot 행을 시리얼 → id 로 옮기고, 맞는 로봇이 없는 행은 지운다(어느 로봇도 가리키지 않음). `move_robot_overrides`(#350)는 걷는다.
- **시리얼 없이 붙은 로봇도 끌 수 있게 된다** — ADR-068 결정 10 을 개정(시리얼 → id)하고 ADR-039 의 「serial 기준」 문장을 같은 개정에서 고친다. 새 ADR 은 만들지 않는다(원칙은 ADR-073 · ADR-091 이 이미 정했다).
- **개발용 로봇** — `CONDUIT_MQTT_ROBOTS` · `FLEET_STUB_ROBOTS` 가 만드는 `CONDUIT-01` · `SIM-01` 은 로스터에 없을 때만 쓰는 이름이 된다. 지금 시리얼로 짝이 맞던 도구(`deploy/seed-protocol-port.ps1` · `client/e2e/seed-data.ts`)는 id 로 맞추거나 `-Roster` 경로로 옮긴다. stub 로봇은 시험용 대역이라 기준정보와 짝을 맞추지 않는다(ADR-070 · 짝이 필요한 시뮬레이션 = robot-sim).

### 2.4 조각

| 조각 | 좌석 | 내용 | 끝 조건 |
|---|---|---|---|
| S0 | Forge | 이 설계 | 이 절 |
| S1 | Forge | 관제 안 = 선언 묶음 · 운반 사실의 열쇠를 id 로 · 이름은 로스터가 갱신 · 로스터 id 필수 · `roster_hash` 에 id(Solution) · 개발용 로봇 이름 | 빨간 시험: 연결된 로봇의 시리얼을 바꾼 로스터 뒤에도 능력 · 설정 · 크기 · 윤곽 · 모델이 그대로 · 프레임 이름은 새 시리얼 · 새 시리얼로 지정한 주문이 접수됨 |
| S2 | Forge | 계약 + Solution = proto 메시지 셋 · 오버라이드 열쇠(관제 · Solution) · 마이그레이션 · `move_robot_overrides` 걷기 · 개정(ADR-068 · ADR-039) · OpenAPI | 빨간 시험: 꺼 둔 로봇의 시리얼을 고친 뒤 오버라이드를 다시 보내도 꺼져 있음 · 보류 중 업데이트가 시리얼을 고친 뒤에도 끝남 · 마이그레이션 시험 |
| S3 | Lux | 콘솔 = 스위치 · 시드 자세 · 종류 표 · 기준정보 링크를 id 로 · 시리얼 안내 문구(`serialChangeHint`) 걷기 | S2 브랜치 위에서 · **S2 와 한 merge**(따로 들어가면 콘솔이 끄는 요청이 거절된다) |
| S4 | Forge + Pulse + Sage | 끝 게이트(Windows 서버 + WSL 전체 · 한 번) · 드릴(임무가 도는 로봇 · 꺼 둔 로봇 · 업데이트 보류 로봇의 시리얼을 고침) · 시드 도구 · Sage 리뷰 | 게이트 초록 · 드릴 기록 · 리뷰 처리 |

순서 = S1 → S2 → S3 → S4. S1 만 먼저 develop 에 넣지 않는다 — 이름만 갱신되고 오버라이드가 시리얼로 남은 사이에는, 고치기 전 행을 쥔 관제가 새 이름으로 찾아 꺼진 로봇을 켜진 것으로 읽는다. S1 – S3 을 한 merge 창에 넣는다.

### 2.5 미확인

- §2.2 는 코드 읽기로만 확인했다.
- `deploy/` 에는 `serial` 이 나오는 파일이 서른 남짓이다(부품 시리얼 포함). 이름으로 쓰는 것은 그대로 두고, 로스터 · 오버라이드 · 업데이트 신호를 시리얼로 맞추는 것만 S2 에서 고친다.

## 3. 기록

- #587 S1(`6adcd9419` · 서브 에이전트 worker · Sonnet · Forge 검수) — 새 시험 여섯이 고치기 전 모두 실패 = §2.2 의 2 – 4 를 실제로 확인. S2(`4aac33cde` · 같은 방식) — 고치기 전 실패 열하나 · 「꺼 둔 로봇이 이름을 바꾼 뒤 켜진 것으로 읽힘」 = `a_switched_off_robot_stays_off_through_a_rename`(§2.2 의 1). Forge 가 더한 것 = 마이그레이션이 전달 세대를 올려 관제에 다시 보냄 · 이름이 겹친 순간에도 채널 연결을 건너뛰지 않음.
- #587 S3(Lux #589 · `lux/task233-s3` `11b251e2c`) — 콘솔 전수 · 함께 고친 결함 셋(오버라이드 쓰기 실패가 보이지 않음 · 딥링크가 선택을 되돌림 · 시드 저장 실패의 까닭). e2e 세 spec 93 중 92 통과 · 1 은 시험 쪽 잘못이라 고치고 관련 4 건만 다시 돌림.
- #587 교차 검토(서브 에이전트 · Fable) = 높음 0 · 중간 1(드릴 도구가 시리얼로 짝을 맞춤 → Pulse S4) · 낮음 4(경고 로그 · 낡은 주석은 고침 `cdee7185c` · 짝 없는 오버라이드 행 삭제와 주문 창 버전 표시는 그대로).
- #587 게이트 = Windows 서버 · WSL 전체 @`8efaf632e` 시험 실패 0 · clippy 는 시험 함수 길이로 실패 → `d62caf96f` 에서 고친 뒤 두 곳 통과. merge `eb4719389`.
- 정한 것(AI) — 기준정보에서 지운 로봇의 오버라이드 행은 지우지 않는다(아직 연결된 로봇이 다시 켜지지 않게). 같은 이름을 새 로봇이 받으면 로스터 밖의 옛 로봇은 이름을 잃는다. 관제와 Solution 은 함께 올린다(섞인 판에서는 꺼 둔 로봇이 켜진 것으로 읽힌다).
- #590 S4 드릴(Pulse · 판 `eb4719389` · 기록 `dot-probe-pulse/storages/drill-590/`) — 수행 중 · 꺼 둔 로봇(다시 보낸 뒤 · 관제 재시작 뒤 · 다시 켠 뒤)의 시리얼을 고침 = 통과 · TASK-261 재시작 드릴 9 · 10 다시 통과. 업데이트 보류 = 대역 로봇으로 통과 · 실제 로봇은 판정 불가(로봇이 보류 작업을 거절하는 기존 결함 → TASK-264).
- #592 Sage 리뷰 2026-12-22 001 = 7 건 가운데 6 고침 · R3 은 고치지 않고 이유를 적음(보고서 §처리). 확인 리뷰는 맡기지 않음 — 새 거절은 잘못된 묶음만 막고, 정상 데이터는 시리얼 유일 색인 · 저장 전 검사 · 마이그레이션이 보장한다. 드릴에는 이 고침이 들어 있지 않다(시험 · 게이트로만 확인).
- #592 게이트 = Windows 서버(fmt · clippy 둘 0 · Solution 816 · agent 196 · 관제 1,586 · `probe-system` 48 · 실패 0) · WSL 전체(Solution 816 · agent 200 · 관제 1,586 · workspace 5,670 · tsc · eslint 0 · vitest 997 · 실패 0) @`a6359418f`. merge `42024d0a0`.
