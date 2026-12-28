-- The order the fleet received counters rows in, as a number that only grows.
-- `received_at` is the host's wall clock: it can step back or repeat, so it
-- stays a record and decides nothing. The cap's delete and the listing order
-- by `arrival`. Rows held already are numbered as the database finds them.
ALTER TABLE ledger.robot_counter_rows
    ADD COLUMN arrival bigint GENERATED ALWAYS AS IDENTITY;

-- A robot's rows, newest first, for the cap.
CREATE INDEX robot_counter_rows_robot_arrival
    ON ledger.robot_counter_rows (robot_id, arrival);

-- Every robot's rows, oldest first, for the listing.
CREATE INDEX robot_counter_rows_arrival
    ON ledger.robot_counter_rows (arrival);

DROP INDEX ledger.robot_counter_rows_received;
