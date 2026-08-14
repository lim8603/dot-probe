-- TASK-064 ④-c-① (#155) — **관제가 넘긴 신호가 서는 자리.**
--
-- ④-b-②b 가 로봇을 안전한 곳에 세우고 붙들면, 관제(Fleet)는 그 사실을 Solution 에
-- **신호로 넘긴다** (ADR-048 §B-2 — 관제는 안전을 만들고 신호만 넘기고, 파일·매니페스트·
-- 원장은 Solution 이 소유한다). 이 표는 그 새 방향이 원장에 서는 자리다: *"이 로봇이 이
-- 릴리즈를 돌 준비가 됐다"* 를 받은 시각과 함께 남긴다.
--
-- ④-c-① 은 **방향만** 세운다 — 이 신호를 받아 실제로 Stage/Install 을 거는 것은 ④-c-②,
-- 설치가 끝나 관제의 hold 를 푸는 것은 ④-c-③ 이다. 그래서 지금 이 표는 **감사 로그**이지
-- 상태 기계가 아니다.
CREATE TABLE sw_update_signals (
    id                UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    -- 신호가 실은 시리얼 원문. 로봇이 지워져도 무엇을 신호했는지는 남는다.
    robot_serial      TEXT        NOT NULL,
    -- 그 시리얼이 가리킨 원장의 로봇. 신호는 **아는 로봇에만** 선다(모르는 로봇은
    -- 핸들러가 거절하므로 삽입 시점엔 늘 값이 있다). 로봇이 지워지면 이 감사도 함께
    -- 간다 — 로봇 없는 준비 신호는 의미가 없다.
    robot_instance_id UUID        NOT NULL REFERENCES robot_instances(id) ON DELETE CASCADE,
    -- 관제가 이 로봇에 돌라고 한 릴리즈. ④-c-② 가 무엇을 깔지 이 값으로 정한다.
    release_id        TEXT        NOT NULL,
    signaled_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 한 로봇의 준비 이력을 시리얼로 훑는 질의(가장 최근이 유효)를 위해.
CREATE INDEX idx_sw_update_signals_instance
    ON sw_update_signals (robot_instance_id, signaled_at DESC);

COMMENT ON TABLE sw_update_signals IS
    'Fleet→Solution 업데이트 준비 신호의 감사 로그 (TASK-064 ④-c-①). 방향만 세운다 — 설치는 ④-c-②.';
