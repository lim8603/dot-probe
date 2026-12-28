-- The order of master-data snapshots sent to fleets (`SyncFleetRequest.snapshot_order`).
-- A send takes the next value before it reads the rows it carries, so a snapshot
-- read later never carries a smaller one, and a fleet refuses one at or below the
-- last it applied: a send held up on the network cannot undo a newer one. One
-- sequence for every solution and scope, shared by every Solution instance.
CREATE SEQUENCE fleet_sync_order;
