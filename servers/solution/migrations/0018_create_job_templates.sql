-- domain_model.md §JobTemplate — job_templates (기준정보, ADR-021)
-- 저장된 재사용 미션 골격(L3). 인스턴스 tier 없음 — 관제에서 파라미터를 채워
-- 미션을 생성(핸드오프). mission_skeleton = 순차 스텝(JSONB 배열): 각 스텝의
-- StepKind = Primitive(VDA5050 표준 action) | PackRef(Approved WorkInstructionPack
-- 참조). `version` = layouts 와 동일한 서버 관리 낙관적 잠금 카운터(1부터 증가).
-- 시각적 DAG(분기·동기·보상)는 TASK-146 이월 — 여기서는 순차 골격만.
CREATE TABLE job_templates (
    id                UUID           PRIMARY KEY DEFAULT gen_random_uuid(),
    name              VARCHAR(200)   NOT NULL,
    description       TEXT,
    mission_skeleton  JSONB          NOT NULL DEFAULT '[]'::jsonb,
    version           INTEGER        NOT NULL DEFAULT 1,
    created_at        TIMESTAMPTZ    NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ    NOT NULL DEFAULT now()
);
