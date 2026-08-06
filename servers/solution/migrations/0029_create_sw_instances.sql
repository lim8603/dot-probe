-- ADR-046 §Decision 1·5·7 — 소프트웨어 3층의 3층(설치본).
--
-- 소프트웨어 카탈로그는 세 층이다:
--   ① SwPackage  = 계열(모델)   — 아직 테이블이 아니다. `sw_packages.name` 이 같은
--                                 행들을 묶은 파생 개념이고, 실제 행으로 올리는 것을
--                                 「계열 실체화」라 부른다(트리거 대기).
--   ② SwRelease  = 버전         — **현행 `sw_packages` 테이블이 실질적으로 이것이다**
--                                 (name + version + hash + signature + 파일).
--   ③ SwInstance = 설치본       — 이 마이그레이션이 만드는 것.
--
-- **인스턴스는 대장의 한 줄이 아니라 「원격 손」이다** (Master #141):
-- probe-agent 를 호스트에 심어 두면 그 호스트에 주문 시뮬·로봇 시뮬·관제·로봇 주행을
-- 화면에서 올린다. 그래서 이 표의 목적은 자산 파악이 아니라 **원격 운영**이고,
-- *"어느 조직에 어떤 모델/버전이 도는가"* 는 그 능력의 부산물이다.
--
-- **조직은 여기 붙는다** — ADR-030 의 스레딩 규칙 그대로 nullable + RESTRICT.
-- #140 은 "솔루션에서 상속"으로 닫았으나 #141 이 정정했다: 설치가 솔루션보다 **앞**이면
-- 상속할 대상이 없다(agent 발견 시점에 솔루션은 없고, 관제·주행 프로그램은 애초에
-- 솔루션 소유가 아니다). 3층 중 조직 칸이 있는 것은 이 표 하나뿐이다.
--
-- **호스트는 아직 별도 테이블이 아니다** — 인스턴스가 들고 있는 좌표로 시작한다.
-- 1급으로 올리는 것은 여러 인스턴스가 한 호스트를 공유하는 사례가 실제로 보일 때다.

CREATE TABLE sw_instances (
    id              UUID         PRIMARY KEY DEFAULT gen_random_uuid(),

    -- ② 릴리즈 참조. RESTRICT — 설치본이 살아 있는 릴리즈를 지우면 "무엇이 도는지"가
    -- 증발한다. 회수는 인스턴스를 먼저 지우는 순서로만 성립한다.
    release_id      UUID         NOT NULL REFERENCES sw_packages(id) ON DELETE RESTRICT,

    -- 조직 라벨(ADR-030). nullable — 발견 직후에는 아직 아무도 안 붙였을 수 있다.
    organization_id UUID         REFERENCES organizations(id) ON DELETE RESTRICT,

    -- 호스트 좌표. `host_name` 은 사람이 읽는 이름, `host_address` 는 닿는 주소.
    -- 둘을 가른 이유는 주소가 바뀌어도 같은 호스트라는 사실이 유지돼야 하기 때문이다.
    host_name       VARCHAR(200) NOT NULL,
    host_address    VARCHAR(255),

    -- 이 설치본이 어떻게 원장에 들어왔는가. agent 가 서기 전에는 전부 'Manual' 이고,
    -- 브로드캐스트가 안 닿는 현장(서브넷·방화벽·L2 경계)에서는 서고 나서도 그렇다.
    -- 발견 경로가 없는 현장이 막다른 길이 되면 안 된다(ADR-046 §치르는 것).
    source          VARCHAR(20)  NOT NULL DEFAULT 'Manual',

    -- 원격에서 본 상태. 'Unknown' 이 기본인 이유 = 등록은 사람이 하고 상태는 agent 가
    -- 말해 주는데, 아직 agent 가 없다. **아무도 안 본 것을 'Running' 이라 적지 않는다.**
    state           VARCHAR(20)  NOT NULL DEFAULT 'Unknown',

    installed_at    TIMESTAMPTZ,
    last_seen_at    TIMESTAMPTZ,

    created_at      TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT now()
);

ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_source_check
    CHECK (source IN ('Manual', 'Discovered'));

ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_state_check
    CHECK (state IN ('Unknown', 'Running', 'Stopped', 'Unreachable'));

-- 같은 호스트에 같은 릴리즈가 두 번 설치될 수는 없다. 버전이 다르면 다른 릴리즈이므로
-- 이 제약은 업그레이드를 막지 않는다 — 업그레이드는 행의 `release_id` 를 옮기는 일이다.
CREATE UNIQUE INDEX idx_sw_instances_host_release ON sw_instances (host_name, release_id);

-- 조직 필터가 이 컬럼의 유일한 용도이고, 조직 삭제 전 참조 검사도 같은 인덱스를 탄다.
CREATE INDEX idx_sw_instances_organization ON sw_instances (organization_id);
CREATE INDEX idx_sw_instances_release ON sw_instances (release_id);

-- 목록 화면은 *"어느 조직에서 어떤 모델·버전이 도는가"* 한 질문에 답해야 하는데,
-- 그 답에는 릴리즈의 이름·버전이 필요하다. `fetch_page` 는 `SELECT * FROM <table>` 을
-- 쓰므로 조인을 뷰로 굳혀 목록이 그대로 읽게 한다(CRUD 는 기반 테이블을 그대로 쓴다).
--
-- ⚠ 뷰의 컬럼 이름은 계약이다 — 클라이언트와 `ListSpec.sortable`·`filter_*` 가 함께 본다.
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
    -- ① 계열: 실체화 전까지는 릴리즈가 들고 있는 문자열이 곧 계열 이름이다.
    p.name               AS package_name,
    p.version            AS release_version,
    p.target_device_type AS target_device_type,
    o.name               AS organization_name
FROM sw_instances i
JOIN sw_packages p ON p.id = i.release_id
LEFT JOIN organizations o ON o.id = i.organization_id;
