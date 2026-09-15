# TASK-186 — 시뮬레이션과 실물은 접속 주소만 다르다 (ADR-073)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#201)** |
| 담당 | Forge + Lux |
| Milestone | MS-008 · MS-006(주소 소비처) |
| Intent | INT-003 · INT-007 |
| ADR | [ADR-073](../../03_design_artifacts/adrs/ADR-073_Simulation_And_Live_Differ_Only_By_Address.md) · ADR-070 Amendment 2 · ADR-069 · ADR-039 |
| 후행 | MS-006 단계 C — 시뮬레이터가 로봇마다 포트를 연다 · **성능 실측 = 되돌림 트리거**(ADR-073 결정 5) |

## 실사 (#201)

| 무엇 | 실측 |
|---|---|
| 커미셔닝 조인 | `fleet_client::assigned_serials` → `serial_number = ANY(instances)` (#127 · 2026-08-02) |
| 검증 · 뷰 · 교체 | `validate_assignments`(UUID · 같은 모델) · 0050 `placements` · `move_assignment_rows` = **개체 id** (`240ff25b` · 2026-09-05) |
| 결과 | 09-05 이후 검증을 지난 배정은 **Fleet 에 0대**(경고만 남는다) · 화면의 라이브 입력은 쉼표 텍스트라 시리얼을 적으면 422 |
| e2e 시드 | `instances: SIM_SERIALS`(시리얼) — 데모 솔루션이 있으면 시드가 거기서 끝나(`seed.setup.ts:221`) 가려졌다 · **빈 DB 에서는 422** · CI 에 e2e 없음 |
| `count` | 커미셔닝이 읽지 않는다 · `move_assignment_rows` 가 「비었고 count 없음」 조건으로만 다룬다 |
| 접속 주소 | `robot_instances` 에 칸 없음 · 호스트 주소는 agent 행 `sw_instances.host_address` |

## 슬라이스

| # | 무엇 | 상태 |
|---|---|---|
| S1 | **배정 = 개체 id 하나(서버)** — 검증이 `count` 를 거절 · 커미셔닝 **id 조인** · 0068 이행(시리얼 문자열 → id · 못 찾은 값은 NOTICE 로 남기고 뺀다 · `count` 행 제거 + NOTICE) · `move_assignment_rows` 의 `count` 조건 정리 · 테스트 = **검증을 지난 배정으로 커미셔닝이 로봇을 선언한다**(없던 단언) · e2e 시드가 id 를 넣는다 | Planned |
| S2 | **배정 탭 한 모양(화면)** — 모델별 개체 고르기(여럿 · 그 모델의 개체만) + 대수 · 초안 / 라이브 문구 갈래 제거 · 목록의 대수 = 개체 수 | Planned |
| S3 | **접속 주소 계약** — 파생(실물 = agent 호스트 + 기본 포트 · 시뮬레이션 = 시뮬레이터 호스트 + 기본 포트 + 순번) + 개체 덮어쓰기 칸 · 읽기 API · 기본 포트의 자리. 소비처(시뮬레이터가 포트를 연다 · 주행 뷰)는 MS-006 | Planned |
