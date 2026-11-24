-- The latest end of an order the retention sweep deleted: every order that
-- ended after it is still in the ledger. How far back the ledger holds its
-- orders is bounded by it, whatever the retention period is now, so raising
-- the period does not claim the orders an earlier sweep took. One row, raised
-- by the sweep as it deletes; none before the first order it deletes. Only
-- adds, so an older fleet reads the ledger as before.
CREATE TABLE ledger.pruned_through (
    only_row    boolean     PRIMARY KEY DEFAULT true CHECK (only_row),
    finished_at timestamptz NOT NULL
);
