# Probe Data Tier (dev)

Local persistence backends for the Solution server and the MS-010 recording
follow-up. Defined in [`docker-compose.yml`](./docker-compose.yml).

| Service | Image | Port | Role | Ref |
|---------|-------|------|------|-----|
| `postgres` | `timescale/timescaledb:2.17.2-pg16` | 5432 | Solution-server RDBMS (+ TimescaleDB ext) | data_model.md §2 |
| `influxdb` | `influxdb:2.7` | 8086 | Robot/sim sensor time-series | data_model.md §5.2 |
| `grafana` | `grafana/grafana:11.3.1` | 3000 | Dashboards | — |

Redis (data_model.md §4) is intentionally omitted — it belongs to the Fleet
server (MS-005). A commented stub is kept in the compose file.

## Quick start

```bash
cd deploy
cp .env.example .env        # edit secrets before any non-local use
docker compose up -d
docker compose ps           # wait for all services (healthy)
```

Defaults (from `.env.example`):

- PostgreSQL — `postgresql://probe:probe@localhost:5432/probe_solution`
- InfluxDB — <http://localhost:8086> (org `probe`, bucket `robot_telemetry`)
- Grafana — <http://localhost:3000> (`admin` / `admin`)

## Applying the Solution schema

The Solution server owns the PostgreSQL schema as `sqlx` migrations
(`servers/solution/migrations`). With the data tier up:

```bash
# From the repo root, with DATABASE_URL pointing at the postgres container.
export DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
cargo run -p probe-solution-server --bin solution-migrate
```

This applies migrations `0001`–`0014` (data_model.md §2). Verify:

```bash
docker compose exec postgres psql -U probe -d probe_solution -c '\dt'
```

## Test data hygiene (#113, 이월 A3)

The dev database used to rot on every test run, and not because the suites were
careless. Four product rules — all correct in operation — make a row outlive the
test that created it:

| Rule | Entity | Residue |
|------|--------|---------|
| logical delete (BR-SOL-05) | users | row stays as `state = 'Deleted'` |
| single-live protection (ADR-020/022) | promoted solutions | API refuses outright |
| `RESTRICT` label references (ADR-030) | organizations, backgrounds | refused while referenced |
| immutable approved record | work-instruction packs | approved packs cannot be deleted |

No amount of teardown code in a spec can get past those through the public API,
so the Solution server carries a **test-only forced-delete path** behind the
`test-support` cargo feature (`servers/solution/src/test_support.rs`).

There are two server binaries. Use the second one for E2E:

| binary | build | use |
|--------|-------|-----|
| `solution-serve` | default features | the real server; what ships |
| `solution-serve-test` | `--features test-support` | local E2E, carries the forced-delete routes |

```bash
cargo run -p probe-solution-server --bin solution-serve-test --features test-support
```

They are separate targets rather than one binary with a flag, and
`solution-serve-test` declares `required-features`, so a default `cargo build` /
`cargo test` skips it entirely. That is deliberate: while the two shared a name,
`cargo test` rebuilt it without the feature and the next start came up looking
perfectly healthy with the routes missing. Separate filenames make that
collision impossible instead of documenting it.

- `solution-serve-test` prints a `THIS BUILD MUST NOT BE DEPLOYED` warning at
  startup. Seeing that line from `solution-serve` means someone built the
  shipping binary with the feature on.
- **Shipped builds must not use `--all-features`** — that would compile the
  bypass into `solution-serve` too. Use the default feature set.
- Without the routes the E2E setup project fails on purpose and no spec runs,
  rather than letting the suite pass while quietly filling the database.

Server integration suites take `TEST_DATABASE_URL`; set `PROBE_REQUIRE_DB=1`
alongside it so a run that forgot the variable fails instead of skipping every
integration test and reporting green (that happened in #109 and #112).

### Cleaning up what already accumulated

```bash
node deploy/purge-test-data.mjs            # dry run — prints what it would remove
node deploy/purge-test-data.mjs --apply    # actually remove
```

Name-pattern based, so it errs toward leaving rows alone. It is for the backlog
that built up before the forced-delete path existed; new residue means a spec is
missing its `cleanup.track(...)` wiring (`client/e2e/fixtures.ts`).

## Teardown

```bash
docker compose down          # keep volumes
docker compose down -v       # drop all data
```
