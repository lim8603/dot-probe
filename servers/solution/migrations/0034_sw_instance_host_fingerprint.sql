-- TASK-167 ③-b (#147) — **건강할 때 적어 둬야 잃었을 때 알아본다.**
--
-- ③-a 가 `GetHostInfo` 를 세워 후보에게 *"무슨 기계인가"* 를 물을 수 있게 했다.
-- 그런데 그 답을 원장의 무엇과 대조할 것인가 — **아무것도 없었다.** `apply_frame`
-- 은 `last_seen_at` 과 `state` 만 쓰고, 승인은 이름·분류·조직만 남긴다. 호스트의
-- 사양은 헬스 프레임으로 흘러 들어와 **로그 한 줄로 지나간다.**
--
-- 그래서 정체를 잃은 호스트가 새 id 로 나타났을 때, 서버가 할 수 있는 말이
-- *"모르겠습니다, 어느 행인지 골라 주세요"* 뿐이다. 200대 현장에서 그 목록은
-- 사람이 눈으로 훑을 것이 아니다.
--
-- 지문은 **그 호스트가 멀쩡할 때** 적혀야 쓸모가 있다. 잃은 뒤에 물어봐야
-- 소용없는 정보이기 때문이다.

-- ## 왜 JSONB 인가 — 대조하는 쪽이 아직 자라는 중이다
--
-- 지금 대조에 쓰는 것은 MAC 목록과 사양 넷이지만, ③ 이 자라면 무엇이 더 붙을지
-- 아직 모른다(디스크 시리얼·보드 UUID·설치 위치 라벨…). 컬럼으로 펴 두면 그때마다
-- 마이그레이션이 붙고, 그중 절반은 **아무도 안 읽는 칸**으로 남는다.
--
-- 대신 **읽는 쪽을 좁혀 둔다** — 이 칸을 해석하는 곳은 `agent_discovery` 하나이고,
-- 그 모양은 `CandidateHostInfo` 가 계약으로 든다. 컬럼이 아니라 **소비처가 하나**인
-- 것이 여기서 드리프트를 막는 장치다.
ALTER TABLE sw_instances
    ADD COLUMN host_info JSONB,
    -- 답한 쪽이 만든 짧은 해시. **다시 당길지를 이 한 칸이 정한다** — 정적이라는
    -- 말은 불변이라는 뜻이 아니다(RAM 증설·디스크 교체·OS 업그레이드).
    -- `SyncFleet`·`SyncSimulation` 의 해시 no-op 과 같은 장치다.
    ADD COLUMN host_info_revision VARCHAR(64),
    -- 언제 본 사양인가. 오래된 지문으로 대조하면 *"안 맞는다"* 가 **기계가 다르다**
    -- 는 뜻인지 **그새 부품이 바뀌었다**는 뜻인지 구분되지 않는다.
    ADD COLUMN host_info_seen_at TIMESTAMPTZ;

-- **감독자 행에만 붙는다.** 상속받는 설치본은 자기 호스트를 따로 갖지 않으므로
-- (`agent_instance_id` 가 감독자를 가리킨다) 거기 지문을 두면 같은 사실이 호스트당
-- 여러 벌이 되고, 갈린 뒤에는 어느 쪽이 참인지 정할 방법이 없다 — 조직을 상속으로
-- 바꾼 것과 **같은 이유, 같은 형태**다 (ADR-030 Amendment 1).
ALTER TABLE sw_instances
    ADD CONSTRAINT sw_instances_host_info_only_on_agents
    CHECK (host_info IS NULL OR agent_id IS NOT NULL);

-- 대조는 **MAC 겹침**이 첫 신호다. 후보 하나를 들고 원장 전체를 훑는 질의라
-- 감독자 행만 걸러 읽을 수 있으면 충분하다 — 현장의 감독자 수는 호스트 수이지
-- 설치본 수가 아니다.
CREATE INDEX idx_sw_instances_host_info
    ON sw_instances (agent_id)
    WHERE host_info IS NOT NULL;

COMMENT ON COLUMN sw_instances.host_info IS
    'GetHostInfo 응답 원문 (TASK-167 ③-b). 정체를 잃은 호스트를 알아보는 재료 — 감독자 행에만 붙는다.';
COMMENT ON COLUMN sw_instances.host_info_revision IS
    '위 값의 짧은 해시. agent 가 만들고, 바뀌면 다시 당긴다.';
