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
cargo run -p probe-solution-server --bin migrate
```

This applies migrations `0001`–`0014` (data_model.md §2). Verify:

```bash
docker compose exec postgres psql -U probe -d probe_solution -c '\dt'
```

## Teardown

```bash
docker compose down          # keep volumes
docker compose down -v       # drop all data
```
