-- ADR-073 (#201, TASK-186 S1) — a robot assignment names robot instances by id.
--
-- Two row forms were stored: `{model_id, count}` (the draft/simulation habit)
-- and `{model_id, instances}`. Commissioning read `instances` as serial numbers
-- (#127) while validation, the placement views (0050 · 0057) and the model swap
-- read them as instance ids (since 2026-09-05), so a validated assignment
-- declared no robot to the fleet. One form stays, in every lifecycle:
--   * an `instances` entry that is an instance id stays;
--   * one that is a serial number becomes that instance's id;
--   * one that is neither is dropped and named in a NOTICE;
--   * the `count` key goes, and a row left naming no instance goes — a count
--     never named a unit, so commissioning never read it (NOTICE).

DO $$
DECLARE
    s        record;
    row_in   jsonb;
    item     jsonb;
    found    uuid;
    ids      jsonb;
    next_set jsonb;
BEGIN
    FOR s IN
        SELECT id, name, robot_assignments
        FROM solutions
        WHERE jsonb_typeof(robot_assignments) = 'array'
    LOOP
        next_set := '[]'::jsonb;
        FOR row_in IN SELECT value FROM jsonb_array_elements(s.robot_assignments)
        LOOP
            ids := '[]'::jsonb;
            IF jsonb_typeof(row_in -> 'instances') = 'array' THEN
                FOR item IN SELECT value FROM jsonb_array_elements(row_in -> 'instances')
                LOOP
                    found := NULL;
                    IF jsonb_typeof(item) = 'string' THEN
                        SELECT r.id INTO found
                        FROM robot_instances r
                        WHERE r.id::text = item #>> '{}' OR r.serial_number = item #>> '{}'
                        ORDER BY (r.id::text = item #>> '{}') DESC
                        LIMIT 1;
                    END IF;
                    IF found IS NULL THEN
                        RAISE NOTICE 'solution % drops assigned robot % — no such instance (ADR-073)', s.name, item;
                    ELSIF NOT ids @> jsonb_build_array(found::text) THEN
                        ids := ids || jsonb_build_array(found::text);
                    END IF;
                END LOOP;
            END IF;
            IF jsonb_array_length(ids) = 0 THEN
                RAISE NOTICE 'solution % drops assignment row % — it names no robot instance (ADR-073)', s.name, row_in;
            ELSE
                next_set := next_set
                    || jsonb_build_array((row_in - 'count') || jsonb_build_object('instances', ids));
            END IF;
        END LOOP;
        IF next_set IS DISTINCT FROM s.robot_assignments THEN
            UPDATE solutions
            SET robot_assignments = next_set, version = version + 1, updated_at = now()
            WHERE id = s.id;
        END IF;
    END LOOP;
END $$;
