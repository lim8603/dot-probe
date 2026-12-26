-- What a person released the robot from: `breaker` (failures in a row), `place_doubted`
-- (where it said it was was not believed), `uncommanded` (it moved with no order). Empty on
-- a row an earlier build wrote, which reads as not known.
ALTER TABLE ledger.breaker_releases
    ADD COLUMN held_for text[] NOT NULL DEFAULT '{}';
