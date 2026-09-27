-- A timeline this database was promoted onto by the fleet that took the lease
-- (ADR-081 D9). The agent of the other host rewinds its database onto this one
-- only when its timeline is here: a database promoted by anything else — a
-- person, a script — may be past a primary that is still written, and rewinding
-- that one would drop commits somebody was told about.
--
-- Older fleets do not read this table: `ledger.compat` stays as it is.
CREATE TABLE ledger.db_promotions (
    timeline   bigint      PRIMARY KEY,
    at         timestamptz NOT NULL DEFAULT now(),
    -- The host whose fleet took the lease and promoted this database.
    host       text        NOT NULL,
    epoch      uuid        NOT NULL,
    generation bigint      NOT NULL
);
