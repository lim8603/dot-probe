-- 0049 — payload types: dimensions · handling · label rule; robot models: reach
-- (TASK-176 ⑧ · design 2nd revision A reply, #189).
--
-- A payload type is described the way the site describes it — outer size in
-- mm, weight, how it is handled ("표준 슬롯 · 단일 적재") and how it is labelled
-- ("QR 라벨 · 좌측 상단"). `handling` and `label_rule` are short site
-- vocabulary with suggestions (`GET /payloads/field-values/{field}`), unlike the
-- free-text `handling_notes` which stays for long cautions. Units live in the
-- column name; the client renders the tag.
--
-- Fixed-kind robots (arms) have a working reach; it is a model property (same
-- model = same reach), so it sits next to the envelope rather than on the
-- instance (design A reply: 「베이스 방향」 = seed_pose.theta, 「작업 반경」 = model).

ALTER TABLE payloads
    ADD COLUMN length_mm  INTEGER CHECK (length_mm IS NULL OR length_mm > 0),
    ADD COLUMN width_mm   INTEGER CHECK (width_mm  IS NULL OR width_mm  > 0),
    ADD COLUMN height_mm  INTEGER CHECK (height_mm IS NULL OR height_mm > 0),
    ADD COLUMN handling   VARCHAR(200),
    ADD COLUMN label_rule VARCHAR(200);

ALTER TABLE robot_models
    ADD COLUMN reach_mm INTEGER CHECK (reach_mm IS NULL OR reach_mm > 0);
