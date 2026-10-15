-- 0104 — a protocol may run over no medium at all: equipment that trades no
-- signals with the robot, such as a plain rack (ADR-085).
--
-- `NONE` joins `IR` and `RF`. A port on such a protocol carries no
-- communication ID and asks no PIO module of the robot; its stages are the
-- robot's own actions with nothing to wait for. Whether the payload is there,
-- or the place is free, is the upstream's word and the robot's sensors.
--
-- The column grows from two characters to four. Both views over it are dropped
-- and created again exactly as 0062 and 0053 left them, since a column a view
-- reads cannot change its type.
--
-- One standard protocol is seeded, `프로브 표준 신호 없는 이재`: dock, transfer,
-- await the transfer, undock. It says no direction, so one body serves a pick
-- and a drop; the task says which.

DROP VIEW protocol_rows;
DROP VIEW protocol_version_rows;

ALTER TABLE protocols ALTER COLUMN medium TYPE VARCHAR(4);
ALTER TABLE protocols DROP CONSTRAINT protocols_medium_check;
ALTER TABLE protocols
    ADD CONSTRAINT protocols_medium_check CHECK (medium IN ('IR', 'RF', 'NONE'));
ALTER TABLE protocol_versions ALTER COLUMN medium TYPE VARCHAR(4);

CREATE VIEW protocol_rows AS
SELECT p.id,
       p.name,
       p.organization_id,
       p.is_system,
       p.medium,
       p.template,
       p.direction,
       p.active_low,
       p.version,
       p.body,
       refs.total AS referenced_by_count,
       refs.live  AS referenced_by_live,
       refs.draft AS referenced_by_draft,
       p.created_at,
       p.updated_at
FROM protocols p
CROSS JOIN LATERAL (
    SELECT count(*)                                     AS total,
           count(*) FILTER (WHERE lifecycle <> 'draft') AS live,
           count(*) FILTER (WHERE lifecycle = 'draft')  AS draft
    FROM (
        SELECT s.id, s.lifecycle FROM solutions s
         WHERE s.protocol_pins @> jsonb_build_array(jsonb_build_object('protocol_id', p.id::text))
        UNION
        SELECT s.id, s.lifecycle
          FROM overlays o
          JOIN solutions s ON s.id = o.solution_id
         WHERE jsonb_typeof(o.data->'equipments') = 'array'
           AND EXISTS (
               SELECT 1
                 FROM jsonb_array_elements(o.data->'equipments') e
                 JOIN equipments eq ON eq.id = (e->>'equipment_id')::uuid
                WHERE jsonb_typeof(eq.ports) = 'array'
                  AND EXISTS (SELECT 1 FROM jsonb_array_elements(eq.ports) port
                               WHERE port->'direct_comm'->>'protocol_id' = p.id::text)
           )
    ) referencing
) refs;

CREATE VIEW protocol_version_rows AS
SELECT v.protocol_id,
       v.version,
       v.name,
       v.medium,
       v.active_low,
       v.body,
       v.restored_from,
       v.created_by,
       u.username AS created_by_name,
       (SELECT count(*) FROM solutions s
         WHERE s.lifecycle <> 'draft'
           AND s.protocol_pins @> jsonb_build_array(
                 jsonb_build_object('protocol_id', v.protocol_id::text, 'version', v.version)))
           AS referenced_by,
       v.created_at
FROM protocol_versions v
LEFT JOIN users u ON u.id = v.created_by;

INSERT INTO protocols (name, is_system, medium, template, direction, body) VALUES
('프로브 표준 신호 없는 이재', true, 'NONE', 'custom', NULL, $j${
  "signals": {
    "robot_to_equipment": [],
    "equipment_to_robot": []
  },
  "stages": [
    {"name": "로봇 도킹", "expect": [], "output": [], "timeout_s": 300, "action": "dock"},
    {"name": "로봇 이재", "expect": [], "output": [], "timeout_s": 60, "action": "transfer"},
    {"name": "로봇 이재 완료", "expect": [], "output": [], "timeout_s": 60, "action": "transfer_done"},
    {"name": "로봇 언도킹", "expect": [], "output": [], "timeout_s": 300, "action": "undock"}
  ]
}$j$);

INSERT INTO protocol_versions (protocol_id, version, name, medium, active_low, body)
SELECT id, version, name, medium, active_low, body
  FROM protocols WHERE is_system AND name = '프로브 표준 신호 없는 이재';
