-- 0107 — a payload's name is unique (ADR-086 D2).
--
-- Orders carry a payload by its name and the fleet keys payload facts by it, so
-- two payloads with one name would make an order ambiguous. Names that already
-- repeat stop the migration with the names listed, rather than a bare
-- constraint error: an operator renames them and runs it again.
DO $$
DECLARE
    repeated TEXT;
BEGIN
    SELECT string_agg(format('%L (%s)', name, n), ', ' ORDER BY name)
      INTO repeated
      FROM (SELECT name, count(*) AS n FROM payloads GROUP BY name HAVING count(*) > 1) d;
    IF repeated IS NOT NULL THEN
        RAISE EXCEPTION 'payload names repeat — rename them before this migration: %', repeated;
    END IF;
END $$;

ALTER TABLE payloads ADD CONSTRAINT payloads_name_unique UNIQUE (name);
