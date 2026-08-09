-- ADR-030 **Amendment 1** (#146) — 조직은 **소유자**이고, **제조사도 조직이다**.
--
-- #145 는 *"A공장 1층에 B·C로보틱스 로봇이 섞이면 조직이 셋"* 이라는 읽기로 설치본이
-- 조직을 각자 들게 했다. 그 문장을 다시 보면 괄호 안이 갈린다 — *"솔루션 = A공장"* 은
-- 소유이고 *"로봇 개체 = 각 제조사"* 는 제조사다. **「섞인다」를 만든 것은 제조사 축**
-- 이었고, 소유로만 읽으면 섞이지 않는다. A공장 바닥의 로봇은 누가 만들었든 A공장 것이다.
--
-- 그래서 이 마이그레이션이 하는 일은 셋이다:
--   ① 제조사에게 **자기 칸**을 준다 (카탈로그 3층)
--   ② 설치본의 조직을 **그 호스트의 agent 에서 상속**시킨다 (#145 되돌림)
--   ③ 이름이 열쇠 노릇을 하려면 **하나여야** 하므로 조직 이름에 UNIQUE 를 건다

-- ## ① 이름 중복 검사 — 참조는 UUID 지만 표시·전송은 이름이다
--
-- `manufacturer_id` 는 uuid 를 가리키므로 **개명이 참조를 끊지 않는다**(Master).
-- 대신 표시도 VDA5050 헤더도 `organizations.name` 을 읽으므로, 같은 이름 조직이 둘이면
-- *"제조사 = 「B로보틱스」"* 가 화면에서 안 갈린다.
--
-- ⚠ **중복이 이미 있으면 이 마이그레이션은 여기서 멈춘다.** 그게 맞다 — 자동으로 합치면
-- 어느 쪽 참조가 어디로 갔는지 아무도 모른다. 사람이 먼저 정리한다.
ALTER TABLE organizations ADD CONSTRAINT organizations_name_unique UNIQUE (name);

-- ## ② 제조사 = 조직 참조. **카탈로그 층**에 붙는다
--
-- 조직(소유자)이 개체 층에만 붙는다는 ADR-030 축 3 은 **그대로다.** 카탈로그가 새로 받는
-- 것은 *"이 모델은 저 고객 것"* 이 아니라 *"이 모델은 저 회사가 만든 것"* 이다.
--
-- 붙는 층은 각 도메인 모양 그대로 — 로봇은 **모델**(같은 모델 = 같은 제조사), 설비는
-- **개체**(설비는 모델 층 없이 표가 하나), SW 는 **계열**(같은 계열 = 같은 공급사).
--
-- nullable 인 이유는 조직 스레딩과 같다(ADR-030 축 2) — 스키마는 열어 두고 운영 정책은
-- 폼에 둔다. `RESTRICT` 인 이유도 같다: 제조사를 지우는 순간 무엇을 만들었는지가 증발한다.
ALTER TABLE robot_models ADD COLUMN manufacturer_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;
ALTER TABLE equipments   ADD COLUMN manufacturer_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;
ALTER TABLE sw_packages  ADD COLUMN manufacturer_id UUID REFERENCES organizations(id) ON DELETE RESTRICT;

-- ## ③ 기존 자유 문자열 이관 — `robot_models.manufacturer`
--
-- 0004 부터 있던 `VARCHAR(200) NOT NULL` 이다. 값이 곧 회사 이름이므로 **같은 이름
-- 조직이 있으면 그것을 쓰고, 없으면 만든다.** 빈 문자열은 조직이 아니다.
INSERT INTO organizations (name)
SELECT DISTINCT btrim(m.manufacturer)
  FROM robot_models m
 WHERE btrim(m.manufacturer) <> ''
   AND NOT EXISTS (SELECT 1 FROM organizations o WHERE o.name = btrim(m.manufacturer));

UPDATE robot_models m
   SET manufacturer_id = o.id
  FROM organizations o
 WHERE o.name = btrim(m.manufacturer);

-- **두 벌로 남기지 않는다.** 문자열을 남겨 두면 조직을 개명한 순간 둘이 갈리고,
-- 그때 어느 쪽이 참인지 정하는 규칙이 또 필요해진다.
ALTER TABLE robot_models DROP COLUMN manufacturer;

CREATE INDEX idx_robot_models_manufacturer ON robot_models (manufacturer_id);
CREATE INDEX idx_equipments_manufacturer   ON equipments (manufacturer_id);
CREATE INDEX idx_sw_packages_manufacturer  ON sw_packages (manufacturer_id);

-- ## ④ 설치본은 **자기 호스트의 agent** 를 가리킨다
--
-- **왜 필요한가** — 상속을 걸려면 *"같은 호스트"* 를 확실히 묶어야 하는데, 지금
-- `sw_instances` 가 호스트를 가리키는 것은 `host_name` 문자열뿐이었다(0029).
-- 이름은 열쇠가 아니다(0032 가 `already_registered` 를 `agent_id` 로 옮긴 이유와 같다).
--
-- **왜 자기참조인가** — 그 호스트를 대표하는 행이 이미 있다. agent 행이다(0032 가
-- `agent_id` 를 부분 유니크로 세웠다). 별도 호스트 표를 지금 만드는 것이 이월 **B45**
-- 이고, 이 FK 는 B45 가 오면 그쪽으로 옮겨 갈 자리다 — **막지 않는다.**
--
-- **RESTRICT** — 감독자를 지우려면 그 호스트의 설치본을 먼저 치운다. 순서가 반대면
-- 남은 설치본이 조직을 잃는다.
ALTER TABLE sw_instances
    ADD COLUMN agent_instance_id UUID REFERENCES sw_instances(id) ON DELETE RESTRICT;

CREATE INDEX idx_sw_instances_agent_instance ON sw_instances (agent_instance_id);

-- agent 행은 자기 자신을 가리키지 않는다 — 상속의 끝이 자기 자신이면 뿌리가 없다.
ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_agent_not_self
    CHECK (agent_instance_id IS NULL OR agent_instance_id <> id);

-- **상속받는 행은 자기 조직을 들지 않는다.** 두 곳에 적히면 개명·이관 때 갈리고,
-- 갈린 뒤에는 어느 쪽이 참인지 정할 방법이 없다. 시안 A-8 이 *"조직이 두 번 나온다"*
-- 로 적발한 것이 화면 문제가 아니라 **모델 문제**였다.
ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_inherited_org_is_empty
    CHECK (agent_instance_id IS NULL OR organization_id IS NULL);

-- ## ⑤ 목록 뷰 — 상속을 **읽는 쪽에서** 합친다
--
-- ⚠ 뷰의 컬럼 이름은 계약이다 — 클라이언트와 `ListSpec` 이 함께 본다.
--
-- `organization_id` 는 **실효값**이다(자기 것 또는 상속). 필터가 이 칸을 타므로
-- *"A고객사에서 도는 소프트웨어"* 가 상속분까지 함께 나온다 — 그게 이 결정의 요점이다.
-- `organization_inherited` 는 화면이 **읽기 전용으로 그릴 근거**다.
DROP VIEW sw_instances_list;
CREATE VIEW sw_instances_list AS
SELECT
    i.id,
    i.artifact_id,
    COALESCE(ag.organization_id, i.organization_id) AS organization_id,
    (i.agent_instance_id IS NOT NULL)               AS organization_inherited,
    i.agent_instance_id,
    i.host_name,
    i.host_address,
    i.host_kind,
    i.agent_id,
    i.source,
    i.state,
    i.installed_at,
    i.last_seen_at,
    i.created_at,
    i.updated_at,
    i.robot_instance_id,
    i.equipment_id,
    a.release_id         AS release_id,
    a.os                 AS os,
    a.package_hash       AS package_hash,
    r.package_id         AS package_id,
    p.name               AS package_name,
    r.version            AS release_version,
    p.target_device_type AS target_device_type,
    p.manufacturer_id    AS package_manufacturer_id,
    COALESCE(ago.name, o.name) AS organization_name,
    rb.serial_number     AS robot_serial_number,
    e.name               AS equipment_name
FROM sw_instances i
JOIN sw_release_artifacts a ON a.id = i.artifact_id
JOIN sw_releases r ON r.id = a.release_id
JOIN sw_packages p ON p.id = r.package_id
LEFT JOIN sw_instances ag ON ag.id = i.agent_instance_id
LEFT JOIN organizations ago ON ago.id = ag.organization_id
LEFT JOIN organizations o ON o.id = i.organization_id
LEFT JOIN robot_instances rb ON rb.id = i.robot_instance_id
LEFT JOIN equipments e ON e.id = i.equipment_id;

-- 계열 목록도 제조사를 싣는다 — 뷰가 이미 있어 공짜다.
DROP VIEW sw_packages_list;
CREATE VIEW sw_packages_list AS
SELECT
    p.id,
    p.name,
    p.target_device_type,
    p.description,
    p.manufacturer_id,
    mo.name AS manufacturer_name,
    p.created_at,
    p.updated_at,
    (SELECT COUNT(*) FROM sw_releases r WHERE r.package_id = p.id)          AS release_count,
    (SELECT r.version FROM sw_releases r WHERE r.package_id = p.id
      ORDER BY r.created_at DESC, r.version DESC LIMIT 1)                   AS latest_version,
    (SELECT COUNT(*)
       FROM sw_instances i
       JOIN sw_release_artifacts a ON a.id = i.artifact_id
       JOIN sw_releases r ON r.id = a.release_id
      WHERE r.package_id = p.id)                                           AS instance_count
FROM sw_packages p
LEFT JOIN organizations mo ON mo.id = p.manufacturer_id;
