-- E2E teardown enabler (#102 A7): world packs are derived, immutable artifacts
-- of their map, so deleting a map removes its packs. Packs pinned by a
-- solution stay protected — solutions.world_pack_hash is NO ACTION, so the
-- cascade (and therefore the map delete) is refused while any solution still
-- pins one of the map's packs.
-- The constraint keeps its creation-time name (0003, pre-0019 rename).
ALTER TABLE world_packs
    DROP CONSTRAINT world_packs_layout_id_fkey;
ALTER TABLE world_packs
    ADD CONSTRAINT world_packs_map_id_fkey
    FOREIGN KEY (map_id) REFERENCES maps (id) ON DELETE CASCADE;
