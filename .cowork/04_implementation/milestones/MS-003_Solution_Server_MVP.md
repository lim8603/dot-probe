# MS-003: Solution Server MVP

> 솔루션(현장) 관리 서버 — 기준정보 CRUD, 솔루션 라이프사이클, OTA, World Pack 생성, sim 인스턴스화(`SimulatorControlPort` driver).

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-003 |
| 관련 Intent | INT-001 (Solution Management) |
| 관련 ADR | ADR-017 (Simulation — Solution = SimulatorControlPort driver) |
| 의존 | MS-001 |
| 상태 | In Progress |
| Task 범위 | TASK-014 ~ TASK-019 |
| 세션 | #067 (2026-06-25) — Phase 0(데이터티어) + TASK-014(스키마) + TASK-015(기준정보 CRUD) + TASK-016(라이프사이클) Done |

---

## 배경 및 의도

### 해결하려는 문제

Probe 시스템의 마스터 서버. 현장(솔루션)을 생성하고, 기준정보(로봇 모델, 맵, 장비)를 관리하고, 솔루션 라이프사이클(Draft → Active → Archived)을 운영한다. OTA 펌웨어 배포와 World Pack(맵 데이터) 생성도 이 서버가 담당한다.

또한 ADR-017(평면 ②)에 따라 Solution 서버는 **`SimulatorControlPort` 의 driver** 다 — sim 모드 솔루션 인스턴스화(로봇 roster·모델·per-robot 통신 인터페이스 선택·world·fidelity), start/stop/reset, speed/scenario 제어, sim 준비상태(preparing→ready→running→stopped) 보고를 담당한다. 단 인스턴스화 **이후** 로봇 주행 제어·텔레메트리는 Fleet↔(sim)로봇이 평면 ①(`FleetInterfacePort`)로 처리한다. **Solution 은 *띄우고*, Fleet 은 *운전*한다.**

### 핵심 기술

- PostgreSQL (data_model.md 기반 스키마)
- Axum REST API
- Ed25519 서명 검증 (OTA)
- probe-world 활용 World Pack 생성
- `SimulatorControlPort` driver (ADR-017, sim 인스턴스화 — 포트 메서드 설계는 TASK-129)

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-014 | PostgreSQL 스키마 마이그레이션 | Forge | **Done (#067)** | data_model.md §2 → sqlx migrations 0001~0014 (14 tables), `servers/solution` 신설 |
| TASK-015 | REST API (기준정보 CRUD) | Forge | **Done (#067)** | Axum + sqlx 런타임쿼리, 기준정보 6종 CRUD + ApiError + `serve` 바이너리 + 통합테스트 4 |
| TASK-016 | 솔루션 라이프사이클 | Forge | **Done (#067)** | solutions 상태머신(Created→Running(Sim/Live)→Stopped) + Promotion Gate, BR-SOL-01/02/03 가드 |
| TASK-017 | OTA API (업로드, 서명, 배포) | Forge | Planned | Ed25519 서명 검증 |
| TASK-018 | World Pack 생성 파이프라인 | Forge | Planned | probe-world IR → 배포 패키지 |
| TASK-019 | Solution Server E2E 테스트 | Sage | Planned | 전체 플로우 검증 |

---

## 참고

- MS-004 Phase 3+와 **병렬 진행 가능** (의존 관계 없음)
- MS-005 (Fleet), MS-007 (Client), MS-008 (Agent)이 이 서버에 의존
- ADR-017 평면 ②: Solution 의 `SimulatorControlPort` driver 역할은 TASK-016(라이프사이클)/TASK-018(World Pack)의 자연 확장이며, 포트 메서드 설계는 **TASK-129** 에서 확정 → MS-006(Simulation) 연계
- 환경 준비 필요: Docker (PostgreSQL), protoc 로컬 설치
- **Phase 0 (#067, 데이터티어)**: `deploy/docker-compose.yml` — PostgreSQL(`timescale/timescaledb:2.17.2-pg16`) + InfluxDB 2.7 + Grafana 11. InfluxDB/Grafana 는 MS-010 후속(Recording 생산자 결선) 대비 동봉. Redis(§4)는 MS-005(Fleet) 영역이라 주석 스텁으로 보류. `deploy/.env.example`(+`.gitignore` `.env` 제외), Grafana datasource provisioning 포함. `docker compose up` → PG/Influx healthy 검증
- **TASK-014 (#067)**: `servers/solution` 크레이트(`probe-solution-server`) + `migrations/0001~0014` (data_model.md §2 14테이블 1:1) + `MIGRATOR`/`connect_and_migrate` + `migrate` 바이너리. 워크스페이스 `sqlx 0.8`(runtime-tokio + tls-rustls) 의존 등록. 실 PG 적용 → 14테이블 + `_sqlx_migrations` 원장 검증, 단위 3 tests(개수/순번/비가역), clippy 0, fmt clean
- **TASK-016 (#067)**: 솔루션 라이프사이클. `entities/solutions.rs` — CRUD + 상태머신(`state`: Created→Running(Simulation|Live)→Stopped + 고장 Error; `start`/`stop`/`environment-profile` 전이) + 가드(BR-SOL-01 Running 중 삭제금지=409 / BR-SOL-02 프로파일 전환 Running 중 금지=409 / LIVE 기동은 최신 게이트 통과 요구=422). 삭제는 트랜잭션으로 promotion_gates 동반 제거. `entities/promotion_gates.rs` — `/solutions/{id}/promotion-gates` 생성·조회, 통과=4체크(replay/benchmark/contract/compat) ∨ force_approved, BR-SOL-03 force 사유필수=422, `latest_gate_passes` 헬퍼(라이프사이클이 소비). `struct_excessive_bools`는 DB 컬럼 1:1 매핑이라 RATIONALE allow. `tests/lifecycle.rs` 통합 3(sim cycle+가드 / LIVE 게이트 게이팅 / force 사유) — 시드 teardown 포함. clippy 0, fmt clean. ADR-017 평면② SimulatorControlPort driver는 TASK-129 선행
- **TASK-015 (#067)**: Axum REST. `app.rs`(`AppState`+`build_router`, `/health` + `/api/v1` 중첩) / `error.rs`(`ApiError` IntoResponse — NotFound=404, Conflict(23505)=409, Validation(23503/23514)=422, Database=500) / `entities/<6>.rs` 기준정보 CRUD(robot_models·robot_instances·equipments·payloads·payload_instances·layouts; sqlx **런타임 `query_as`**, JSONB=`serde_json::Value`, layouts version 서버측 증가) / `serve` 바이너리(부팅 마이그레이션 + graceful shutdown). `tests/crud.rs` 통합테스트 4(실 DB 게이트 `TEST_DATABASE_URL` — 미설정 시 skip, CI 무해): health/전체 라이프사이클/404/409. 라이브 HTTP 스모크 검증. clippy 0, fmt clean. 제외(각 소유 Task): users=인증, work_instruction_packs=승인, world_packs=TASK-018, solutions/promotion_gates=TASK-016, sw_packages=TASK-017
