-- 호스트 분류 — *"이 호스트가 무엇인가"* (TASK-160, Master #145).
--
-- ## 왜 설치 때가 아니라 승인 때인가
--
-- #145 에서 결속(`robot_instance_id`·`equipment_id`)의 입력 자리를 **설치 폼**으로
-- 잡았다가 Master 가 되돌렸다. 이유가 둘이고 둘 다 실무다:
--
--   ① *"인스턴스 설치에 일일이 로봇, 설비를 선택하게 하는건 아니라고봐"* — 한 호스트에
--      SW 를 열 개 깔면 같은 답을 열 번 한다.
--   ② **비대화형 설치** — *"agent 특성상, 백그라운드 서비스로 설치되서 운용될꺼라
--      winget이나 apt 등으로 설치되는게 일반적일 텐데, ID입력하는 창이 나오게 하는것도
--      힘들어보여."* 그래서 **설치 시점에 사람에게 물을 수가 없다.**
--
-- → *"결국 agent를 스캔해서 등록할 때, agent의 이름? host분류? 등을 같이 등록하게 해서
-- 관리하는게 좋아보이는데"* (Master). **승인은 이미 사람이 판단하는 자리다**
-- (ADR-047 §Decision 3 — 발견은 신뢰가 아니고 원장 진입은 승인이다). 거기서 이미 조직을
-- 붙이므로, 칸이 늘 뿐 관문이 늘지 않는다. 그리고 원장에 두면 **정정이 재설치가 아니다** —
-- 로봇 PC 를 다른 로봇에 옮겨 달면 한 줄을 고친다.
--
-- ## 「분류」는 둘이고, 이것은 호스트 쪽이다
--
--   * **패키지 분류**(`sw_packages.target_device_type`) = 이 **소프트웨어가** 어느 종류
--     호스트에 깔리는가. `robot-drive` → 로봇 컨트롤러.
--   * **호스트 분류**(이 칸) = 이 **호스트가** 무엇인가. `R-110` → 로봇.
--
-- 낱말이 다른 이유는 층이 다르기 때문이다 — 패키지 쪽 `charger_fw` 는 *충전기 펌웨어*(SW
-- 종류)이고 호스트 쪽 `Equipment` 는 *설비*(기계)다. 둘을 이으면 설치 목록이 저절로
-- 좁혀진다(막는 것이 아니라 유도하는 것 — 설치를 가르는 관문은 여전히 OS 하나다).
--
-- ⚠ **분류는 호스트의 성질인데 이 표는 설치본마다 한 행이다** — 같은 호스트의 설치본이
-- 여럿이면 값이 중복된다. 조직과 반대다(조직은 *누구 것이냐*라 설치본마다 다를 수 있다).
-- 중복을 없애는 것은 「호스트를 1급으로」이고 **이월 B45** 가 그 자리를 든다. 그때까지는
-- 승인이 agent 행에 적고, 나머지 설치본은 같은 호스트의 그 값을 기본으로 따라간다.

ALTER TABLE sw_instances ADD COLUMN host_kind VARCHAR(20);

-- ## 이름을 고칠 수 있게 하면 이름은 더 이상 열쇠가 아니다
--
-- 승인이 이름을 받는 순간 **`already_registered` 가 깨진다** — 원장은 사람이 준 이름을
-- 들고 후보는 OS 호스트명을 알리므로, 이름으로 대조하던 검사가 **같은 기계를 못 알아보고
-- 두 번 승인시킨다.** 그래서 이름을 여는 것과 **열쇠를 옮기는 것은 한 몸**이다.
--
-- 열쇠는 `agent_id` 다 — `AgentAnnouncement` 주석이 *"호스트에 영속. 재시작해도 같아야
-- 같은 후보로 합쳐진다"* 라고 적어 둔 값이고, 이름·주소와 달리 **사람도 DHCP 도 바꾸지
-- 않는다.** 이름 기능이 없었더라도 이쪽이 옳았다: PC 이름을 바꾸면 옛 검사는 원장을
-- 놓쳤다.
--
-- agent 행에만 있다(다른 설치본은 자기 agent 를 통해 산다). **부분 유니크**라 한 agent 가
-- 두 번 원장에 설 수 없다 — 화면의 안내가 아니라 제약이 막는다.
ALTER TABLE sw_instances ADD COLUMN agent_id VARCHAR(64);

CREATE UNIQUE INDEX idx_sw_instances_agent_id
    ON sw_instances (agent_id) WHERE agent_id IS NOT NULL;

ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_host_kind_check
    CHECK (host_kind IS NULL OR host_kind IN ('Server', 'Robot', 'Equipment'));

-- **결속은 분류를 따른다.** 분류가 「로봇」이 아닌데 로봇이 붙어 있으면 둘 중 하나는
-- 거짓이고, 어느 쪽이 거짓인지 알 방법이 없다. 두 칸이 서로를 지키게 둔다.
--
-- 반대 방향은 강제하지 않는다 — 분류가 「로봇」인데 아직 어느 로봇인지 안 정한 상태는
-- **정상**이다(그 로봇이 아직 기준정보에 없을 수 있다). 분류는 승인 때 정해지고 결속은
-- 나중에 붙어도 된다.
ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_kind_matches_binding
    CHECK (
        (robot_instance_id IS NULL OR host_kind = 'Robot')
        AND (equipment_id IS NULL OR host_kind = 'Equipment')
    );

CREATE INDEX idx_sw_instances_host_kind ON sw_instances (host_kind);

-- ⚠ 뷰의 컬럼 이름은 계약이다 — 클라이언트와 `ListSpec` 이 함께 본다.
DROP VIEW sw_instances_list;
CREATE VIEW sw_instances_list AS
SELECT
    i.id,
    i.artifact_id,
    i.organization_id,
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
    o.name               AS organization_name,
    rb.serial_number     AS robot_serial_number,
    e.name               AS equipment_name
FROM sw_instances i
JOIN sw_release_artifacts a ON a.id = i.artifact_id
JOIN sw_releases r ON r.id = a.release_id
JOIN sw_packages p ON p.id = r.package_id
LEFT JOIN organizations o ON o.id = i.organization_id
LEFT JOIN robot_instances rb ON rb.id = i.robot_instance_id
LEFT JOIN equipments e ON e.id = i.equipment_id;
