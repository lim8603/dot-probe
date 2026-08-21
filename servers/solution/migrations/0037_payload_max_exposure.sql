-- TASK-066 ③-a — **페이로드가 노출돼 있어도 되는 최대 시간.**
--
-- 어떤 운반물은 오래 실려 다니면 품질·안전 창을 넘긴다(식거나, 상하거나, 규격 시간을
-- 초과한다). 그것은 개별 주문의 성질이 아니라 **페이로드 종류의 성질**이라, 페이로드
-- 기준정보에 산다. 관제(Fleet)는 이 값을 InitFleet 로 받아 운반 주문 접수 시각 + 이
-- 시간을 기한으로 스탬프하고, 넘기면 그 주문을 DeadlineExceeded 로 종결한다.
--
-- NULL = **제한 없음**(대부분의 종류). 0 이 아니라 NULL 로 두는 이유는 0 이 "즉시 초과"라는
-- 뜻이 되어 버리기 때문이다 — 제한이 없는 것과 제한이 0 인 것은 다른 사실이다. CHECK 로
-- 양수만 허용해, 실수로 0 이나 음수가 들어오면 조용히 저장되지 않고 거절된다.
ALTER TABLE payloads
    ADD COLUMN max_exposure_secs INTEGER
        CHECK (max_exposure_secs IS NULL OR max_exposure_secs > 0);

COMMENT ON COLUMN payloads.max_exposure_secs IS
    'Maximum time (seconds) this payload type may stay exposed before its order '
    'is judged overdue (TASK-066 ③-a). NULL = no limit.';
