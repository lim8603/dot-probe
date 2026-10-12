# TASK-186 — 시뮬레이션과 실물은 접속 주소만 다르다 (ADR-073)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#291)** — 잔여 주인 = S3 접속 주소 계약 TASK-210 S0(이월 B64 흡수) 〔닫기 전: **S1 · S2 Done (#201)** · S3 → MS-006(소비처와 함께)〕 |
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
| S1 | **배정 = 개체 id 하나(서버)** — 검증이 `count` 를 거절 · 커미셔닝 **id 조인** · 0068 이행(시리얼 문자열 → id · 못 찾은 값은 NOTICE 로 남기고 뺀다 · `count` 행 제거 + NOTICE) · `move_assignment_rows` 의 `count` 조건 정리 · 테스트 = **검증을 지난 배정으로 커미셔닝이 로봇을 선언한다**(없던 단언) · e2e 시드가 id 를 넣는다 | **Done (#201)** |
| S2 | **배정 탭 한 모양(화면)** — 모델별 개체 고르기(여럿 · 그 모델의 개체만) + 대수 · 초안 / 라이브 문구 갈래 제거 · 목록의 대수 = 개체 수 | **Done (#201)** |

## S1 · S2 실측 (#201)

| 어디 | 무엇 |
|---|---|
| `validate_assignments` | `count` 는 422(「retired — name the robot instances」) · `instances` 는 비지 않은 배열 · **생성 · 수정 경로도 같은 검증**(전에는 전용 엔드포인트만 검사 — 생성 본문의 `count` 가 그대로 들어갔다) |
| `fleet_client` | `assigned_instances` → `Uuid` · `own_roster` = `WHERE i.id = ANY($1)` · **공개** — 통합 테스트가 실 DB 로 조인을 단언한다 |
| 0068 | 개발 DB 실측: 라이브 데모 `["SIM-01","SIM-02"]` → 두 개체 id · v8 → v9 · NOTICE 0(버린 값 없음) · 마이그레이션 67 → 68 |
| 화면 | 콤보 하나에 전체 로봇(모델로 묶음 · 배정된 로봇은 후보에서 빠짐 · 규칙 23) · 표 = 모델 · 로봇 칩 · 대수 · 빼기 = 칩 하나(P3) · 초안 / 라이브 문구 제거 · 로케일 3벌(수량 · 인스턴스 · 쉼표 입력 은퇴) · 브라우저 실측(데모 = SIM-01 · SIM-02 · 2대) |
| 테스트 | `assignments.rs`(커미셔닝 단언 · 거절 8 · 생성 경로 count 422) · `type_swap.rs`(count 행 → 같은 모델의 다른 개체) · `e2e.rs` · `lifecycle.rs`(개체를 만들어 배정) · `fleet_client` 단위(id · 시리얼은 id 가 아니다) · vitest `robotCountOf` |
| 게이트 | fmt 0 · clippy 0 · solution default **303**(302 + 단위 1) · test-support **312** · tsc 0 · eslint 0 · vitest 293 |
| S3 | **접속 주소 계약** — 파생(실물 = agent 호스트 + 기본 포트 · 시뮬레이션 = 시뮬레이터 호스트 + 기본 포트 + 순번) + 개체 덮어쓰기 칸 · 읽기 API · 기본 포트의 자리. 소비처(시뮬레이터가 포트를 연다 · 주행 뷰)는 MS-006 | **보류 → MS-006 (#201 AI 판단)** — 규칙은 ADR-073 결정 4 가 이미 적었고, 이 주소를 읽는 쪽이 MS-006 전까지 없다. 지금 칸 · 엔드포인트를 세우면 부르는 곳 없는 계약이 된다(메모리 「추상은 소비자 둘부터」). 소비처와 함께 세운다 |
