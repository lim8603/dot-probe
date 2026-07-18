-- ADR-024 — 배경 / Map / 레이아웃 3층 명명 확정.
--
-- `layout` 이라는 식별자로 배경을 가리키지 않는다: 배경(전역 불변 마스터)의
-- 기술 식별자는 `Map` / `maps`, `layout` 은 솔루션의 합성(배경 핀 + 오버레이)
-- 에만 쓴다. UI 라벨은 이미 "배경"이므로 사용자 대면 변화는 없다.
--
-- 유지: `promotion_gates.layout_integrity_passed` — 이 "Layout Integrity" 는
-- ADR-020 의 합성 무결성 검사이므로 규칙상 `layout` 이 맞다 (개명 대상 아님).
--
-- 하위호환 별칭(뷰/alias 라우트)은 두지 않는다 — 두 이름이 공존하면 명명
-- 드리프트가 해소되지 않고 형태만 바뀐다 (ADR-024 Consequences).

ALTER TABLE layouts RENAME TO maps;

ALTER TABLE world_packs RENAME COLUMN layout_id TO map_id;
ALTER INDEX idx_world_packs_layout RENAME TO idx_world_packs_map;

ALTER TABLE solutions RENAME COLUMN layout_id TO map_id;
ALTER INDEX uniq_solutions_live_per_layout RENAME TO uniq_solutions_live_per_map;
