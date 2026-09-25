-- Fleet order ledger (ADR-077): the only copy of every order the fleet accepted.
-- Plain PostgreSQL DDL, so it runs with or without the timescaledb extension.

CREATE SCHEMA IF NOT EXISTS ledger;

-- One order = one row. State, end reason and payload place are columns so the
-- statistics read them directly; `record` is the fleet's `OrderRecord` as is.
CREATE TABLE ledger.orders (
    order_id         uuid        PRIMARY KEY,
    host_system      text        NOT NULL,
    external_id      text        NOT NULL,
    source           text        NOT NULL,
    state            text        NOT NULL,
    end_reason       text,
    cancel_kind      text,
    payload_location jsonb,
    record           jsonb       NOT NULL,
    -- The order's mission DAG.
    missions         jsonb       NOT NULL DEFAULT '[]'::jsonb,
    -- Bindings of robots that cannot recover them on their own (ADR-052) only.
    bindings         jsonb       NOT NULL DEFAULT '{}'::jsonb,
    received_at      timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    finished_at      timestamptz
);

-- Duplicate intake check. A rejected order does not hold its external id, so
-- the upstream may resend it.
CREATE UNIQUE INDEX orders_host_external_uq
    ON ledger.orders (host_system, external_id)
    WHERE state <> 'rejected';

-- Restart reload: the orders still in flight.
CREATE INDEX orders_unfinished_idx
    ON ledger.orders (received_at)
    WHERE finished_at IS NULL;

-- Retention sweep and finished-order lookups.
CREATE INDEX orders_finished_at_idx
    ON ledger.orders (finished_at)
    WHERE finished_at IS NOT NULL;

-- One state change = one row, append-only. It is also the outbox: a NULL
-- `*_sent_at` is an event not yet delivered to that consumer.
CREATE TABLE ledger.order_events (
    seq              bigserial   PRIMARY KEY,
    order_id         uuid        NOT NULL REFERENCES ledger.orders (order_id) ON DELETE CASCADE,
    at               timestamptz NOT NULL DEFAULT now(),
    sim_time_ms      bigint,
    kind             text        NOT NULL,
    body             jsonb       NOT NULL DEFAULT '{}'::jsonb,
    actor_sub        text,
    actor_role       text,
    upstream_sent_at timestamptz,
    stream_sent_at   timestamptz
);

CREATE INDEX order_events_order_seq_idx
    ON ledger.order_events (order_id, seq);

CREATE INDEX order_events_upstream_unsent_idx
    ON ledger.order_events (seq)
    WHERE upstream_sent_at IS NULL;

CREATE INDEX order_events_stream_unsent_idx
    ON ledger.order_events (seq)
    WHERE stream_sent_at IS NULL;
