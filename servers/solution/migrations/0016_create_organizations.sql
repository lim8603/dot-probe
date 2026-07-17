-- domain_model.md §Organization — organizations (기준정보, TASK-155)
-- 용도 중립 그룹/식별 라벨. 격리·권한·과금 경계가 아니다(라벨 전용).
CREATE TABLE organizations (
    id          UUID           PRIMARY KEY DEFAULT gen_random_uuid(),
    name        VARCHAR(200)   NOT NULL,
    code        VARCHAR(100)   UNIQUE,
    contact     VARCHAR(300),
    notes       TEXT,
    created_at  TIMESTAMPTZ    NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ    NOT NULL DEFAULT now()
);
