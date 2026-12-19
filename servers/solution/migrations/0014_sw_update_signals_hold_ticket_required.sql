-- Every signal carries the hold ticket of the fleet's request that raised it (no
-- row exists without one), so the column no longer admits NULL. The unique
-- index stays partial: it is unchanged and still serves the same lookups.
ALTER TABLE sw_update_signals ALTER COLUMN hold_ticket SET NOT NULL;
