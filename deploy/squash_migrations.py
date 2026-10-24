"""Squashes a server's SQL migrations into one baseline, and proves it the same.

A release keeps one migration per database (`0001_baseline.sql`): the schema and
the system rows the migrations left. This script builds it from every file in the
migrations folder, an earlier baseline among them, and checks it the only way that
counts: a database migrated through the old files and one migrated by the new
baseline alone must dump the same schema and hold the same seeded rows. Only then
does it replace the folder's files with the baseline; git keeps the old ones.

  python deploy/squash_migrations.py solution
  python deploy/squash_migrations.py solution --dry-run   # check, change nothing

Ids the migrations drew at random and the rows' timestamps are left to the database
at install, as the migrations left them; the check compares rows without them, and a
key pointing at another seeded row by its name. Every database migrated by the old
files must be made again afterwards: sqlx refuses a history it does not recognise.
Needs the development data tier (docker compose) running.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

SERVERS = {
    "solution": {
        "container": "probe-postgres",
        "folder": REPO / "servers" / "solution" / "migrations",
        "schemas": ["public"],
        # This install's own identity, drawn when the database is made.
        "drawn": {("public.solution_settings", "server.id"):
                  ("value", "to_jsonb(gen_random_uuid()::text)")},
    },
    "fleet": {
        "container": "probe-timescale",
        "folder": REPO / "servers" / "fleet" / "migrations",
        "schemas": ["ledger"],
    },
}
USER = "probe"
OLD, NEW = "probe_squash_old", "probe_squash_new"
BASELINE = "0001_baseline.sql"
# Columns left to the database at install when their default draws the value.
DRAWN = {"id", "created_at", "updated_at"}

# Lines pg_dump writes for psql or for a restore session: sqlx cannot run the first,
# and the search path one would leave its connection without a schema.
DROPPED = re.compile(
    r"^(\\(un)?restrict |SET |SELECT pg_catalog\.set_config\(|--$|-- Dumped |-- PostgreSQL database dump)"
)


def psql(container: str, db: str, sql: str | None = None, stdin: bytes | None = None,
         single: bool = False) -> str:
    args = ["docker", "exec", "-i", container, "psql", "-U", USER, "-d", db, "-q", "-At",
            "-v", "ON_ERROR_STOP=1"]
    if single:
        args.append("-1")
    if sql is not None:
        args += ["-c", sql]
    done = subprocess.run(args, input=stdin, capture_output=True)
    if done.returncode != 0:
        sys.exit(f"psql on {db} failed: {done.stderr.decode(errors='replace')}")
    return done.stdout.decode()


def fresh(container: str, db: str):
    psql(container, "postgres", f"DROP DATABASE IF EXISTS {db}")
    psql(container, "postgres", f"CREATE DATABASE {db}")


def migrate(container: str, db: str, sources: list[bytes]):
    """Each source in its own transaction, as sqlx runs a migration."""
    for source in sources:
        psql(container, db, stdin=source, single=True)


def schema(container: str, db: str, schemas: list[str]) -> str:
    args = ["docker", "exec", container, "pg_dump", "-U", USER, "-d", db, "--schema-only",
            "--no-owner", "--no-privileges", "--exclude-table=_sqlx_migrations"]
    for s in schemas:
        args += ["--schema", s]
    done = subprocess.run(args, capture_output=True)
    if done.returncode != 0:
        sys.exit(f"pg_dump on {db} failed: {done.stderr.decode(errors='replace')}")
    kept = [line for line in done.stdout.decode().splitlines() if not DROPPED.match(line)]
    text = re.sub(r"\n{3,}", "\n\n", "\n".join(kept)).strip() + "\n"
    # The default schema already exists in every database.
    return text.replace("CREATE SCHEMA public;\n", "")


def comparable(text: str) -> str:
    """`text` with each `IN (...)` check on a varchar written one way.

    PostgreSQL stores `x IN ('a', 'b')` on a varchar as `ANY ((ARRAY['a'::character
    varying, ...])::text[])`, and reads that back as `ANY (ARRAY[('a'::character
    varying)::text, ...])`: the same check, deparsed two ways.
    """
    literal_list = r"(?:'(?:[^']|'')*')"

    def plain(items: str) -> str:
        return "ANY (ARRAY[" + ", ".join(re.findall(literal_list, items)) + "])"

    text = re.sub(r"ANY \(\(ARRAY\[((?:" + literal_list + r"::character varying(?:, )?)+)\]\)::text\[\]\)",
                  lambda m: plain(m.group(1)), text)
    return re.sub(r"ANY \(ARRAY\[((?:\(" + literal_list + r"::character varying\)::text(?:, )?)+)\]\)",
                  lambda m: plain(m.group(1)), text)


def tables(container: str, db: str, schemas: list[str]) -> list[str]:
    """Tables holding rows, each after the seeded tables its keys point at."""
    listed = ",".join(f"'{s}'" for s in schemas)
    names = psql(container, db, f"""
        SELECT n.nspname || '.' || c.relname FROM pg_class c
          JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE c.relkind = 'r' AND n.nspname IN ({listed})
           AND c.relname <> '_sqlx_migrations' ORDER BY 1""").split()
    held = [t for t in names if psql(container, db, f"SELECT count(*) FROM {t}").strip() != "0"]
    parents = {t: set(psql(container, db, f"""
        SELECT n.nspname || '.' || c.relname FROM pg_constraint k
          JOIN pg_class c ON c.oid = k.confrelid
          JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE k.contype = 'f' AND k.conrelid = '{t}'::regclass""").split()) & set(held) - {t}
               for t in held}
    ordered: list[str] = []
    while len(ordered) < len(held):
        ready = sorted(t for t in held if t not in ordered and parents[t] <= set(ordered))
        if not ready:
            sys.exit(f"cyclic keys among {sorted(set(held) - set(ordered))}")
        ordered += ready
    return ordered


def columns(container: str, db: str, table: str) -> list[tuple[str, str]]:
    """The columns a seeded row is written with: all but those whose default draws them."""
    schema_name, name = table.split(".", 1)
    found = psql(container, db, f"""
        SELECT column_name || '|' || data_type || '|' || coalesce(column_default, '')
          FROM information_schema.columns
         WHERE table_schema = '{schema_name}' AND table_name = '{name}'
         ORDER BY ordinal_position""").splitlines()
    kept = []
    for line in found:
        column, data_type, default = line.split("|", 2)
        drawn = "gen_random_uuid()" in default or "now()" in default
        if not (column in DRAWN and drawn):
            kept.append((column, data_type))
    return kept


def references(container: str, db: str, table: str, seeded: list[str]) -> dict[str, str]:
    """Each single key column of `table` pointing at another seeded table."""
    found = psql(container, db, f"""
        SELECT a.attname || '|' || n.nspname || '.' || c.relname FROM pg_constraint k
          JOIN pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = k.conkey[1]
          JOIN pg_class c ON c.oid = k.confrelid
          JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE k.contype = 'f' AND k.conrelid = '{table}'::regclass""").split()
    return {c: p for c, p in (r.split("|") for r in found) if p in seeded and p != table}


def literal(value, data_type: str) -> str:
    if value is None:
        return "NULL"
    if data_type in ("jsonb", "json"):
        text = json.dumps(value, ensure_ascii=False, indent=2)
        if "$j$" in text:
            sys.exit("a JSON value holds the $j$ quote")
        return f"$j${text}$j$"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (int, float)):
        return repr(value)
    return "'" + str(value).replace("'", "''") + "'"


def data(container: str, db: str, schemas: list[str], drawn: dict) -> tuple[str, dict]:
    """The seeded rows as INSERTs, and the same rows as the check compares them.

    A value in `drawn`, keyed by table and the row's name, is written as the
    expression that draws it at install and left out of the comparison: copying
    it would give every install the one value this database drew.
    """
    statements, compared = [], {}
    seeded = tables(container, db, schemas)
    for table in seeded:
        cols = columns(container, db, table)
        names = [c[0] for c in cols]
        refs = references(container, db, table, seeded)
        order = ", ".join(c for c in ("name", "key", "version") if c in names) or names[0]
        found = json.loads(psql(container, db, f"SELECT coalesce(json_agg(to_jsonb(t) ORDER BY "
                                               f"{order}), '[]') FROM {table} t"))
        statements.append(f"-- {table}")
        compared[table] = []
        for row in found:
            values = []
            draw = drawn.get((table, row.get("name", row.get("key"))))
            for name, data_type in cols:
                parent = refs.get(name)
                if draw and name == draw[0]:
                    values.append(draw[1])
                    row[name] = "<drawn at install>"
                elif parent and row[name] is not None:
                    row[name] = psql(container, db, f"SELECT name FROM {parent} "
                                                    f"WHERE id = '{row[name]}'").strip()
                    values.append(f"(SELECT id FROM {parent} WHERE name = "
                                  f"{literal(row[name], 'text')})")
                else:
                    values.append(literal(row[name], data_type))
            statements.append(f"INSERT INTO {table} ({', '.join(names)}) VALUES\n  ("
                              + ", ".join(values) + ");")
            compared[table].append({n: row[n] for n in names})
        statements.append("")
    return "\n".join(statements), compared


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("server", choices=sorted(SERVERS))
    parser.add_argument("--dry-run", action="store_true", help="check, change nothing")
    args = parser.parse_args()
    config = SERVERS[args.server]
    container, folder, schemas = config["container"], config["folder"], config["schemas"]
    drawn = config.get("drawn", {})
    sys.stdout.reconfigure(line_buffering=True)

    old = sorted(folder.glob("*.sql"))
    if len(old) < 2:
        print(f"{folder} holds {len(old)} file: nothing to squash")
        return 0
    print(f"migrating {OLD} through {len(old)} files")
    fresh(container, OLD)
    migrate(container, OLD, [f.read_bytes() for f in old])
    old_schema = schema(container, OLD, schemas)
    old_data, old_rows = data(container, OLD, schemas, drawn)
    baseline = (
        f"-- The {args.server} database as its migrations up to {old[-1].name} left it,\n"
        f"-- squashed into one: the schema, then the system rows they seeded. Ids and\n"
        f"-- timestamps the rows draw are left to the database at install. Written and\n"
        f"-- proven the same as the files it replaced by deploy/squash_migrations.py.\n\n"
        f"-- Schema\n\n{old_schema}\n-- System rows\n\n{old_data}"
    ).encode()

    print(f"migrating {NEW} by the baseline alone")
    fresh(container, NEW)
    migrate(container, NEW, [baseline])
    new_schema = schema(container, NEW, schemas)
    new_rows = data(container, NEW, schemas, drawn)[1]

    differs = []
    if comparable(new_schema) != comparable(old_schema):
        differs.append("schema")
        out = REPO / "storages" / "squashed"
        out.mkdir(parents=True, exist_ok=True)
        (out / f"{args.server}-old-schema.sql").write_text(old_schema, encoding="utf-8")
        (out / f"{args.server}-new-schema.sql").write_text(new_schema, encoding="utf-8")
        print(f"schema differs: compare the two files in {out}")
    differs += [f"rows of {t}" for t in sorted(set(old_rows) | set(new_rows))
                if old_rows.get(t) != new_rows.get(t)]
    for db in (OLD, NEW):
        psql(container, "postgres", f"DROP DATABASE IF EXISTS {db}")
    if differs:
        print("not the same: " + ", ".join(differs))
        return 1
    print(f"same schema, same {sum(len(v) for v in old_rows.values())} seeded rows "
          f"in {len(old_rows)} tables")
    if args.dry_run:
        return 0
    for f in old:
        f.unlink()
    (folder / BASELINE).write_bytes(baseline)
    print(f"{folder / BASELINE} replaces {len(old)} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
