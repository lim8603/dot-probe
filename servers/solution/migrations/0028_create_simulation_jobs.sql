-- ADR-043 — 시뮬레이션 작업 도메인: 예약은 파일이 아니라 솔루션의 것이다.
--
-- simulation_jobs = 실행 설정 헤더(시나리오), 솔루션당 N개 + 활성 1(부분 유니크).
-- push(SyncSimulation, TASK-158 ②)는 활성 잡만 나간다 — 비활성 시나리오 편집은
-- 시뮬레이터에 닿지 않는다. simulation_reservations = 발행 규칙 행 단위
-- (order-sim `Schedule` 전수, #135 ⓪ 실사). `position` 은 표시 순서이자 발행
-- 결정론의 일부다 — order-sim 의 시드 RNG 가 예약 순서대로 소모되므로(BR-004)
-- 순서가 바뀌면 같은 시드도 다른 발행이 된다.
--
-- FK 는 소유 관계라 CASCADE (overlays 관례) — 솔루션 없는 시나리오는 무의미하다.
-- `version` = 서버 관리 낙관적 잠금 카운터 (maps 관례, ETag/If-Match).
CREATE TABLE simulation_jobs (
    id           UUID             PRIMARY KEY DEFAULT gen_random_uuid(),
    solution_id  UUID             NOT NULL REFERENCES solutions (id) ON DELETE CASCADE,
    name         VARCHAR(200)     NOT NULL,
    active       BOOLEAN          NOT NULL DEFAULT false,
    -- 실행 설정 — 구 env ORDER_SIM_RATE / ORDER_SIM_SEED / ORDER_SIM_CANCEL_RATE.
    -- DB 가 SSOT 가 되고 env·파일은 미소속 기동의 폴백으로만 남는다 (ADR-043 ⑤).
    rate         DOUBLE PRECISION NOT NULL DEFAULT 1.0,
    seed         BIGINT           NOT NULL DEFAULT 1,
    cancel_rate  DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    version      INTEGER          NOT NULL DEFAULT 1,
    created_at   TIMESTAMPTZ      NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ      NOT NULL DEFAULT now(),
    CONSTRAINT simulation_jobs_rate_positive CHECK (rate > 0),
    CONSTRAINT simulation_jobs_seed_non_negative CHECK (seed >= 0),
    CONSTRAINT simulation_jobs_cancel_rate_range CHECK (cancel_rate >= 0 AND cancel_rate <= 1)
);

-- 활성은 솔루션당 최대 1 — push 대상 판별의 유일 축. activate 핸들러가 형제
-- 강등과 승격을 한 트랜잭션으로 하므로 정상 경로에서는 걸리지 않고, 경합만
-- 여기서 409 로 죽는다.
CREATE UNIQUE INDEX simulation_jobs_one_active
    ON simulation_jobs (solution_id) WHERE active;

CREATE TABLE simulation_reservations (
    id           UUID          PRIMARY KEY DEFAULT gen_random_uuid(),
    job_id       UUID          NOT NULL REFERENCES simulation_jobs (id) ON DELETE CASCADE,
    name         VARCHAR(200)  NOT NULL,
    origin       VARCHAR(200)  NOT NULL,
    destination  VARCHAR(200)  NOT NULL,
    payload_type VARCHAR(200)  NOT NULL,
    period_secs  BIGINT        NOT NULL,
    jitter_secs  BIGINT        NOT NULL DEFAULT 0,
    priority     INTEGER       NOT NULL DEFAULT 0,
    -- `limit` 는 SQL 예약어라 열 이름만 limit_count 다 — API 는 order-sim
    -- `Schedule.limit` 그대로 `limit` 로 낸다.
    limit_count  BIGINT,
    paused       BOOLEAN       NOT NULL DEFAULT false,
    extra_json   JSONB,
    steps        JSONB         NOT NULL DEFAULT '[]'::jsonb,
    position     INTEGER       NOT NULL DEFAULT 0,
    version      INTEGER       NOT NULL DEFAULT 1,
    created_at   TIMESTAMPTZ   NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ   NOT NULL DEFAULT now(),
    CONSTRAINT simulation_reservations_period_positive CHECK (period_secs > 0),
    CONSTRAINT simulation_reservations_jitter_non_negative CHECK (jitter_secs >= 0),
    CONSTRAINT simulation_reservations_priority_non_negative CHECK (priority >= 0),
    CONSTRAINT simulation_reservations_limit_non_negative CHECK (limit_count IS NULL OR limit_count >= 0)
);

CREATE INDEX simulation_reservations_job ON simulation_reservations (job_id, position);
