-- domain_model.md §Organization (ADR-030) — 조직을 라벨로 확정하고 스레딩을 연다.
--
-- #094 는 "소비처 없음(YAGNI)"으로 스레딩을 미뤘고, 그 판단은 그때 옳았다.
-- 소비처가 생겼다: 아홉 개 기준정보 화면이 조직별로 걸러 보기를 요구한다.
--
-- 조직은 **라벨이다**. 격리·권한·과금 경계가 아니다. 그래서:
--   * 모든 참조는 NULL 을 허용한다 — 라벨의 본질은 "붙여도 되고 안 붙여도 된다"이고,
--     NOT NULL 은 반드시 "미분류" 같은 sentinel 조직을 만들어 낸다.
--     사용자만 폼에서 필수로 걸어 운영 정책을 먼저 시험한다(DB 는 열어 둔다).
--   * ON DELETE RESTRICT — 라벨이 사라져도 데이터는 남아야 하는데, SET NULL 이면
--     조직 하나를 지우는 순간 어디에 붙어 있었는지가 조용히 증발한다.
--     대신 삭제를 막고 무엇이 참조 중인지 말해 준다(409).
--   * 어떤 쿼리도 조직으로 행을 **숨기지** 않는다. 필터는 사용자가 거는 것이다.
--
-- 붙는 대상 = 현장·고객 데이터, 안 붙는 대상 = 벤더 카탈로그(robot_models ·
-- payloads · sw_packages). 로봇/페이로드는 **개체(instance)** 에만 붙는다.

-- 조직 자신의 상태. 참조가 남으면 삭제가 막히므로(RESTRICT), 쓰지 않게 된 조직을
-- 목록·선택기에서 치울 방법이 없으면 선택지가 늘기만 한다. 비활성은 "새 참조를
-- 받지 않는다"는 뜻이고 기존 참조는 그대로 둔다(이력 보존).
ALTER TABLE organizations
    ADD COLUMN state VARCHAR(20) NOT NULL DEFAULT 'Active';

ALTER TABLE organizations
    ADD CONSTRAINT organizations_state_check CHECK (state IN ('Active', 'Inactive'));

ALTER TABLE users                  ADD COLUMN organization_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;
ALTER TABLE maps                   ADD COLUMN organization_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;
ALTER TABLE robot_instances        ADD COLUMN organization_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;
ALTER TABLE payload_instances      ADD COLUMN organization_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;
ALTER TABLE equipments             ADD COLUMN organization_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;
ALTER TABLE work_instruction_packs ADD COLUMN organization_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;
ALTER TABLE job_templates          ADD COLUMN organization_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;
ALTER TABLE solutions              ADD COLUMN organization_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;

-- 필터가 이 컬럼의 유일한 용도다. 인덱스가 없으면 조직 필터마다 전체 스캔이 되고,
-- 삭제 전 참조 검사(8개 테이블 COUNT)도 같은 인덱스를 탄다.
CREATE INDEX idx_users_organization                  ON users(organization_id);
CREATE INDEX idx_maps_organization                   ON maps(organization_id);
CREATE INDEX idx_robot_instances_organization        ON robot_instances(organization_id);
CREATE INDEX idx_payload_instances_organization      ON payload_instances(organization_id);
CREATE INDEX idx_equipments_organization             ON equipments(organization_id);
CREATE INDEX idx_work_instruction_packs_organization ON work_instruction_packs(organization_id);
CREATE INDEX idx_job_templates_organization          ON job_templates(organization_id);
CREATE INDEX idx_solutions_organization              ON solutions(organization_id);
