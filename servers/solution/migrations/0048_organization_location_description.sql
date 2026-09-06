-- 0048 — organizations: `contact` → `location`, `notes` → `description`
-- (TASK-176 조직 슬라이스 · design 2nd revision A, #189).
--
-- The organization card asks two questions a reader actually has — *where is
-- it* and *what is it* — not "who do I call" (contact lives on users since
-- 0047) or a free-form scratchpad. Same nullable columns, new names; the wire
-- follows (`Organization.location` / `.description`), so this is a rename in
-- one step rather than a dual-write.

ALTER TABLE organizations RENAME COLUMN contact TO location;
ALTER TABLE organizations RENAME COLUMN notes TO description;

COMMENT ON COLUMN organizations.location IS 'Free-text location (site / building) — design 2nd revision 2.x, #189';
COMMENT ON COLUMN organizations.description IS 'One-line description for readers of the card — replaces the notes scratchpad';
