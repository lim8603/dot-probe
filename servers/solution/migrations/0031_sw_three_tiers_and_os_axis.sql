-- ADR-046 §Decision 1 실행 완결 + **OS 축 신설** (TASK-160 슬라이스 0, #145).
--
-- 0029 는 3층 중 3층(`sw_instances`)만 세우고 1층은 "계열 실체화 = 트리거 대기"로
-- 남겼다. **시안이 그 트리거였다** — 패키지 탭이 계열을 행으로 세우고 `+추가`·`편집`을
-- 걸며, 배포 대상을 계열의 성질로 올린다(버전이 올라가도 안 바뀐다).
--
-- 그리고 시안 검수가 **없던 축을 하나 찾아냈다** (Master, 2026-08-06):
--   *"어느 SW배포 사이트나 환경에서도 OS용 설치파일을 먼저 받게 되는데"*
-- 지금 릴리즈는 파일 하나·해시 하나·서명 하나다. ADR-046 이 3층을 정의할 때도,
-- #144 가 설치 경로를 관통시킬 때도 이 축이 없었다.
--
-- ## 세 층 + 아티팩트
--
--   ① sw_packages           = 계열(모델)   — 이 마이그레이션이 **새로 만든다**
--   ② sw_releases           = 버전         — 옛 `sw_packages` 가 실은 이것이었다
--   ②' sw_release_artifacts = OS별 빌드    — 파일 · hash · 서명이 여기로 내려간다
--   ③ sw_instances          = 설치본       — 0029, 이제 **아티팩트**를 가리킨다
--
-- **왜 OS마다 릴리즈 행이 아닌가 (D1)** — 같은 버전의 Linux 빌드와 Windows 빌드는
-- 한 판에서 나온 것이다. 두 행으로 두면 *"이 버전"* 이 원장에 없고 **문자열 비교로만**
-- 존재하는데, 그것이 정확히 지금 계열이 겪던 결함이다. 한 층 아래에서 같은 실수를
-- 반복하지 않는다. 시안의 *"목록은 버전 한 행, 노트는 버전 단위"* 도 이 모양에서만 산다.
--
-- **왜 설치본이 아티팩트를 가리키는가 (D2)** — 호스트에 실제로 깔린 것은 OS 빌드
-- 하나다. 계열·버전·OS 는 전부 파생이라 뷰가 실어 준다.
--
-- **배포 대상은 라벨이지 관문이 아니다 (D3, Master #145)** — 실측 결과 판정에 쓰이는
-- 곳은 옛 OTA `/deploy` 한 곳뿐이고 그것도 **부르는 쪽의 자기신고**와 대조한다.
-- #144 의 실제 설치 경로는 이 값을 읽지 않는다. 거르는 것은 **OS 하나**다.
--
-- **조직은 손대지 않는다** — 한 현장에 조직이 여럿 섞이고(A공장 · B로보틱스 · C로보틱스)
-- HW 회사와 SW 회사가 다를 수 있다. 설치본이 조직을 **각자** 든다(0029 그대로).

-- 뷰가 옛 이름을 붙들고 있으므로 먼저 걷는다. 맨 아래에서 새 모양으로 다시 세운다.
DROP VIEW sw_instances_list;

-- ---------------------------------------------------------------------------
-- ② 옛 `sw_packages` 는 이름만 패키지고 내용은 릴리즈였다. 이름을 사실에 맞춘다.
-- ---------------------------------------------------------------------------
ALTER TABLE sw_packages RENAME TO sw_releases;
ALTER INDEX idx_sw_packages_hash RENAME TO idx_sw_releases_hash;

-- ---------------------------------------------------------------------------
-- ① 계열(모델). 이름이 곧 정체성이라 UNIQUE — 오타로 계열이 갈리는 것이 실체화의
--    첫 번째 동기였다(#140).
-- ---------------------------------------------------------------------------
CREATE TABLE sw_packages (
    id                 UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    name               VARCHAR(200) NOT NULL,

    -- **라벨이다** (D3). 사람이 *"이건 로봇에 깔리는 것"* 이라 알아보는 용도이고
    -- 설치를 막지 않는다. 막는 것은 OS 아티팩트의 존재 여부다.
    target_device_type VARCHAR(100) NOT NULL,

    -- 계열 설명. 시안의 패키지 상세가 읽는다.
    description        TEXT,

    created_at         TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ  NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_sw_packages_name ON sw_packages (name);

-- 기존 릴리즈에서 계열을 뽑아 세운다. 같은 이름에 배포 대상이 갈린 행이 있으면
-- `MIN` 이 하나를 고른다 — 계열이 배포 대상을 하나만 들기 때문이고, 그런 데이터는
-- 애초에 두 계열로 갈렸어야 하는 것이다.
INSERT INTO sw_packages (name, target_device_type)
SELECT name, MIN(target_device_type)
FROM sw_releases
GROUP BY name;

-- ---------------------------------------------------------------------------
-- ② 릴리즈를 계열 아래로 넣는다.
-- ---------------------------------------------------------------------------
ALTER TABLE sw_releases ADD COLUMN package_id UUID REFERENCES sw_packages(id) ON DELETE RESTRICT;

UPDATE sw_releases r SET package_id = p.id FROM sw_packages p WHERE p.name = r.name;

ALTER TABLE sw_releases ALTER COLUMN package_id SET NOT NULL;

-- 계열이 든 것은 릴리즈에서 뺀다 — 같은 사실을 두 곳에 두면 갈린다(KB #33).
ALTER TABLE sw_releases DROP COLUMN name;
ALTER TABLE sw_releases DROP COLUMN target_device_type;

-- 한 계열에 같은 버전은 하나다. OS 는 아래 아티팩트가 가른다.
CREATE UNIQUE INDEX idx_sw_releases_package_version ON sw_releases (package_id, version);
CREATE INDEX idx_sw_releases_package ON sw_releases (package_id);

-- ---------------------------------------------------------------------------
-- ②' OS별 빌드. 파일·해시·서명이 여기로 내려온다.
-- ---------------------------------------------------------------------------
CREATE TABLE sw_release_artifacts (
    id              UUID         PRIMARY KEY DEFAULT gen_random_uuid(),

    -- 릴리즈가 사라지면 그 빌드도 의미가 없다. 이쪽만 CASCADE 인 이유 = 아티팩트는
    -- 릴리즈의 **부품**이지 독립 개체가 아니다(설치본은 아티팩트를 RESTRICT 로 잡는다).
    release_id      UUID         NOT NULL REFERENCES sw_releases(id) ON DELETE CASCADE,

    os              VARCHAR(20)  NOT NULL,

    package_hash    VARCHAR(64)  NOT NULL,
    signature       VARCHAR(128) NOT NULL,
    file_size_bytes BIGINT,
    storage_path    VARCHAR(500) NOT NULL,

    created_at      TIMESTAMPTZ  NOT NULL DEFAULT now()
);

ALTER TABLE sw_release_artifacts
    ADD CONSTRAINT sw_release_artifacts_os_check
    CHECK (os IN ('linux', 'windows', 'macos'));

-- 한 릴리즈에 OS 하나당 빌드 하나.
CREATE UNIQUE INDEX idx_sw_release_artifacts_release_os ON sw_release_artifacts (release_id, os);
-- 같은 바이트를 두 번 올릴 수 없다 — 옛 `idx_sw_packages_hash` 가 이 자리로 내려온다.
CREATE UNIQUE INDEX idx_sw_release_artifacts_hash ON sw_release_artifacts (package_hash);

-- 기존 릴리즈의 아티팩트를 옮긴다.
-- ⚠ **OS 축 이전 행은 OS 를 모른다.** 그 값을 지어내는 대신 사실을 적어 둔다 —
-- #145 실측에서 개발 원장의 `sw_releases`(옛 `sw_packages`)는 **0행**이었고, 출하된
-- 릴리즈는 존재한 적이 없다. 그러므로 이 backfill 이 실제로 옮기는 것은 개발/테스트
-- 잔재뿐이고, `linux` 는 그 잔재에만 닿는 가정이다.
INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, file_size_bytes, storage_path)
SELECT id, 'linux', package_hash, signature, file_size_bytes, storage_path
FROM sw_releases;

DROP INDEX idx_sw_releases_hash;
ALTER TABLE sw_releases DROP COLUMN package_hash;
ALTER TABLE sw_releases DROP COLUMN signature;
ALTER TABLE sw_releases DROP COLUMN file_size_bytes;
ALTER TABLE sw_releases DROP COLUMN storage_path;

-- ---------------------------------------------------------------------------
-- ③ 설치본은 **아티팩트**를 가리킨다 (D2).
-- ---------------------------------------------------------------------------
ALTER TABLE sw_instances
    ADD COLUMN artifact_id UUID REFERENCES sw_release_artifacts(id) ON DELETE RESTRICT;

UPDATE sw_instances i
SET artifact_id = a.id
FROM sw_release_artifacts a
WHERE a.release_id = i.release_id;

-- 옛 유니크는 `(host_name, release_id)` 였다. 뜻은 그대로 — 한 호스트에 같은 빌드가
-- 두 번 설치될 수 없고, 버전이 다르면 다른 아티팩트이므로 업그레이드를 막지 않는다
-- (업그레이드는 행의 `artifact_id` 를 옮기는 일이다).
DROP INDEX idx_sw_instances_host_release;
DROP INDEX idx_sw_instances_release;
ALTER TABLE sw_instances DROP COLUMN release_id;
ALTER TABLE sw_instances ALTER COLUMN artifact_id SET NOT NULL;

CREATE UNIQUE INDEX idx_sw_instances_host_artifact ON sw_instances (host_name, artifact_id);
CREATE INDEX idx_sw_instances_artifact ON sw_instances (artifact_id);

-- ---------------------------------------------------------------------------
-- 목록 뷰 — ⚠ 컬럼 이름은 계약이다(클라이언트와 `ListSpec` 이 함께 본다).
-- ---------------------------------------------------------------------------

-- 릴리즈 목록은 *"어느 계열의 어떤 버전이고 어느 OS 로 나왔는가"* 에 한 행으로 답한다.
-- OS 는 **집약해서** 싣는다 — 시안이 버전 한 행에 OS 아이콘을 접어 보이기 때문이고,
-- 행을 OS 로 쪼개면 D1 이 막으려던 모양이 목록에서 되살아난다.
CREATE VIEW sw_releases_list AS
SELECT
    r.id,
    r.package_id,
    r.version,
    r.created_at,
    p.name                                            AS package_name,
    p.target_device_type                              AS target_device_type,
    COUNT(a.id)                                       AS artifact_count,
    COALESCE(STRING_AGG(a.os, ',' ORDER BY a.os), '') AS os_list,
    -- ⚠ `SUM(bigint)` 은 **numeric** 을 돌려준다(`COUNT` 는 bigint 인데). 캐스트를 빼면
    -- 뷰는 멀쩡히 서고 목록 조회만 디코딩에서 죽는다 — 스키마가 아니라 **집계 함수의
    -- 반환형**이 계약이다.
    COALESCE(SUM(a.file_size_bytes), 0)::BIGINT       AS total_size_bytes
FROM sw_releases r
JOIN sw_packages p ON p.id = r.package_id
LEFT JOIN sw_release_artifacts a ON a.release_id = r.id
GROUP BY r.id, r.package_id, r.version, r.created_at, p.name, p.target_device_type;

-- 패키지 목록은 시안의 패키지 탭 그대로 — 계열 · 배포 대상 · 릴리즈 수 · 최신 버전 ·
-- 설치본 수. **최신 버전은 등록 시각 기준**이다(시맨틱 버전 정렬은 DB 에서 거짓말을
-- 하기 쉽다 — `1.10.0` < `1.9.0`. 정렬이 필요해지면 그때 파싱해 칸을 늘린다).
CREATE VIEW sw_packages_list AS
SELECT
    p.id,
    p.name,
    p.target_device_type,
    p.description,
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
FROM sw_packages p;

-- 설치본 목록 — 0030 의 모양에 **OS** 가 붙고, 계열·버전이 조인 두 단을 건너온다.
CREATE VIEW sw_instances_list AS
SELECT
    i.id,
    i.artifact_id,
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
