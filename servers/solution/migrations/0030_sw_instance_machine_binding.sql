-- TASK-065 §결정 1 — 설치본이 **어느 개체**인지 (#143 결정 · #144 구현).
--
-- ADR-048 §3 의 안전 조건 넷(위치·전원·작업·모드)은 관제가 아는 것인데, 관제는
-- **로봇**을 알지 이 호스트를 모른다. 둘을 잇는 줄이 없으면 SW 업데이트 주문이
-- *"이 설치본을 위해 어느 로봇을 안전한 곳으로 보내야 하는가"* 에 답할 수 없다.
--
-- **왜 이쪽이 드는가** — 결속이 생기는 사건이 **설치**이고, 그 순간 만들어지는
-- 행이 `sw_instances` 다. 반대로 `robot_instances` 에 호스트 칸을 두면 소프트웨어보다
-- 먼저 존재하는 기준정보에 소프트웨어 사실을 적는 것이 되고, 로봇 한 대를 다른
-- 호스트로 옮길 때 **기준정보를 고치게** 된다.
--
-- **왜 다형 참조가 아닌가** — `(kind, id)` 한 칸이면 끝나지만 참조 무결성을 잃는다.
-- 이 스키마는 조직 라벨 하나까지 RESTRICT 로 지키고 있어(ADR-030) 여기만 느슨하게
-- 둘 이유가 없다. 이월 **B13 의 설비 잔여가 `equipment_id` 로 함께 닫힌다.**

ALTER TABLE sw_instances
    ADD COLUMN robot_instance_id UUID REFERENCES robot_instances(id) ON DELETE RESTRICT,
    ADD COLUMN equipment_id      UUID REFERENCES equipments(id)      ON DELETE RESTRICT;

-- 한 설치본은 **최대 한 대**를 든다. 둘 다 NULL 이 정상이다 — 관제 서버나 주문
-- 시뮬이 도는 호스트는 어떤 기계도 아니다(ADR-048 §Context ④).
ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_one_machine
    CHECK (num_nonnulls(robot_instance_id, equipment_id) <= 1);

-- 반대 방향 조회 — *"이 로봇의 소프트웨어는 무엇인가"* 는 로봇 상세가 묻는다.
CREATE INDEX idx_sw_instances_robot ON sw_instances (robot_instance_id);
CREATE INDEX idx_sw_instances_equipment ON sw_instances (equipment_id);

-- 목록은 **이름**을 보여 줘야 한다: 사람이 고르는 것은 UUID 가 아니라 시리얼이다.
-- ⚠ 뷰의 컬럼 이름은 계약이다 — 클라이언트와 `ListSpec` 이 함께 본다.
DROP VIEW sw_instances_list;
CREATE VIEW sw_instances_list AS
SELECT
    i.id,
    i.release_id,
    i.organization_id,
    i.host_name,
    i.host_address,
    i.source,
    i.state,
    i.installed_at,
    i.last_seen_at,
    i.created_at,
    i.updated_at,
    i.robot_instance_id,
    i.equipment_id,
    p.name               AS package_name,
    p.version            AS release_version,
    p.target_device_type AS target_device_type,
    o.name               AS organization_name,
    -- 결속된 개체의 사람이 읽는 이름. 둘 중 하나만 채워지고, 둘 다 비면 이 호스트는
    -- 어떤 기계도 아니다.
    r.serial_number      AS robot_serial_number,
    e.name               AS equipment_name
FROM sw_instances i
JOIN sw_packages p ON p.id = i.release_id
LEFT JOIN organizations o ON o.id = i.organization_id
LEFT JOIN robot_instances r ON r.id = i.robot_instance_id
LEFT JOIN equipments e ON e.id = i.equipment_id;
