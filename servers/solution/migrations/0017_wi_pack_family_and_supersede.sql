-- TASK-137 스코프 B — 작업지시서 버전 계보 + BR-SOL-08 이전버전 비활성.
--
-- family_id = 버전 계보 식별자(#094 Master 결정 — 명시적 계보). 새 팩은 고유
-- family, "새 버전"(clone)은 부모의 family 를 물려받는다. 승인 시 같은 family 의
-- 이전 Approved 팩을 Superseded 로 비활성(BR-SOL-08).
ALTER TABLE work_instruction_packs
    ADD COLUMN family_id UUID NOT NULL DEFAULT gen_random_uuid();

CREATE INDEX idx_work_instruction_packs_family ON work_instruction_packs (family_id);

-- pack_hash 는 무결성 검증용(BR-ROB-06 — 로봇이 받은 콘텐츠가 이 해시와 일치하는지
-- 확인)이지 dedup 키가 아니다. 같은 계보의 새 버전(clone)은 편집 전 동일 콘텐츠를
-- 가질 수 있어 유일 제약을 제거하고 조회용 비유일 인덱스로 대체한다.
DROP INDEX idx_work_instruction_packs_hash;
CREATE INDEX idx_work_instruction_packs_hash ON work_instruction_packs (pack_hash);
