-- domain_model.md §Solution — overlays (ADR-020 축1: 오버레이 = 솔루션 소유)
--
-- 배경(maps)은 전역 불변 마스터이고, 그 위에 얹히는 기하 —— 존·노드·링크·
-- 포트/앵커·배치 —— 는 솔루션이 소유한다(1:1). 레이아웃 = 이 둘의 합성이며,
-- 편집기(TASK-059)가 편집하는 대상이 바로 이 행이다.
--
-- `data` JSONB 스키마(TASK-059A tracer 범위 = zones 만):
--   { "zones": [ { "id": str, "name": str, "taxonomy": enum6,
--                  "polygon": [[x,y], ...] }, ... ] }
-- 나머지 오버레이 종류(nodes/links/anchors/equipments)는 같은 봉투에 키를
-- 추가하며 자란다 — 종류마다 테이블을 쪼개지 않는 이유는 편집기가 항상 한
-- 덩어리로 읽고 쓰기 때문(부분 저장 단위가 없다).
--
-- `version` = 서버 관리 낙관적 잠금 카운터(1부터). 편집기는 ETag/If-Match 로
-- 충돌을 감지한다. 행이 없는 솔루션은 version 0 의 빈 오버레이로 읽힌다.
CREATE TABLE overlays (
    id           UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    solution_id  UUID         NOT NULL UNIQUE REFERENCES solutions (id) ON DELETE CASCADE,
    data         JSONB        NOT NULL DEFAULT '{"zones": []}'::jsonb,
    version      INTEGER      NOT NULL DEFAULT 1,
    created_at   TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ  NOT NULL DEFAULT now()
);
