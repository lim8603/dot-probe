-- TASK-064 ④-c-② (#156) — **신호가 감사 로그에서 상태 기계가 된다.**
--
-- ④-c-① 은 방향만 세웠다: `sw_update_signals` 는 *"이 로봇이 이 릴리즈를 돌 준비가
-- 됐다"* 를 받은 시각만 남기는 감사 로그였다(0035 의 주석 그대로). ④-c-② 가 그 신호를
-- 받아 **실제로 Stage/Install 을 거는** 코디네이터를 세우면, 그 설치가 어디까지 갔는지가
-- 원장에 있어야 한다 — 안 그러면 워커가 같은 신호를 매 틱 다시 걸거나(재구동), 재시작이
-- 도중에 끊긴 설치를 영영 잊는다.
--
-- 그래서 이 표에 **상태 축**을 붙인다. 워커는 `pending` 을 집어 `installing` 으로 claim 하고
-- (동시 두 워커가 같은 행을 안 집게 `FOR UPDATE SKIP LOCKED`), 끝나면 `installed`/`failed`.
-- 실패 사유는 운영자가 다음 수를 알도록 남긴다(그 OS 빌드가 없다 · agent 가 안 답했다 ·
-- 아래 축이 거절했다).
--
-- ④-c-③(완료 loopback — 설치 완료 → hold 닫힘 → 로봇 복귀)은 이 `installed` 를 읽어
-- Fleet 에 되돌아가는 방향을 세운다. 지금은 그 칸을 **세우기만** 한다.

ALTER TABLE sw_update_signals
    -- pending → installing → installed | failed. 자유 문자열이 아니라 닫힌 어휘 —
    -- 워커가 이 값으로 분기하지 문장을 파싱하지 않는다.
    ADD COLUMN status         TEXT        NOT NULL DEFAULT 'pending',
    -- 실패했을 때만 채워진다. 성공/대기 중엔 NULL 이 정상이다.
    ADD COLUMN failure_reason TEXT,
    -- 워커가 이 신호를 claim 한 시각(첫 시도). 재시작이 남긴 `installing` 을 가려낸다.
    ADD COLUMN attempted_at   TIMESTAMPTZ,
    -- installed 또는 failed 로 확정된 시각.
    ADD COLUMN completed_at   TIMESTAMPTZ;

ALTER TABLE sw_update_signals
    ADD CONSTRAINT sw_update_signals_status
    CHECK (status IN ('pending', 'installing', 'installed', 'failed'));

-- 워커의 뜨거운 질의는 *"아직 안 건 신호"* 다 — 부분 인덱스로 pending 만 훑는다.
CREATE INDEX idx_sw_update_signals_pending
    ON sw_update_signals (signaled_at)
    WHERE status = 'pending';
