-- The oldest fleet that can still read this ledger (ADR-077 Amendment 1).
-- Migrations only add, so a fleet one version back reads what a newer one
-- wrote. A migration that an older fleet could not read past raises
-- `min_reader` to the migration version a reader must have; a standby below it
-- does not take the lease and answers `standby_incompatible` instead.
CREATE TABLE ledger.compat (
    id         smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    min_reader bigint   NOT NULL
);
INSERT INTO ledger.compat (id, min_reader) VALUES (1, 1);
