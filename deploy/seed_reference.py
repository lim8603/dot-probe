"""Puts a reference seed into Solution over its REST API, and promotes it (ADR-100).

Reads the folder `solution-seed` wrote (bundle.json, overlay.json, background.dxf)
and puts in, in order, what a person would through the console: the background
as a drawing import with its layer semantics, the payloads, the robot models
(their slots naming the payloads they take) and robots, the
equipment types and units with each port's standard protocol, then a solution on
that background with the overlay (each placement's stand-in id swapped for its
unit's) and the robots assigned. Every row is found by its name before it is
made, so running again changes nothing; a unit is found by its tag and its type,
whose name carries the seed's. A seed drawn again after it went live publishes its
changed drawing as the background's newest version, and when the live solution
differs from the bundle it is copied into a fresh draft pinned to that version,
which `--promote` puts live in its place. Once the robots are in, it writes the drive
simulator's roster (`roster.toml` beside the bundle) by the ids Solution gave them.

The seed's solution names a fleet install of its own on this host, recorded under
a package named for the seed: a live fleet belongs to its background, so another
background's live solution never lends the seed its install. See ADR-082.

`--promote` promotes the seed and prints the gate's checks: the server's
promotion is the verdict on the seed, the generator's own checks the quick one.
`--start` starts the live seed, first stopping whatever solution runs
on the same fleet address: the installs differ, the fleet process is one.

Needs the stack up and built (the release is signed with the stack's OTA key):

  cargo run -p probe-solution-server --bin solution-seed -- \\
      data/reference_seeds/BATT-50.toml --out storages/seeds/BATT-50
  python deploy/seed_reference.py storages/seeds/BATT-50 --promote --start

Exit 0 = everything put in (and promoted, started, as asked).
"""

import argparse
import json
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
# The most rows Solution lists in one page, whatever more is asked for.
PAGE_SIZE = 100


class Api:
    """The Solution REST API, signed in."""

    def __init__(self, base: str, user: str, password: str):
        self.base = base.rstrip("/") + "/api/v1"
        self.token = None
        self.token = self.call("POST", "/auth/login", {"username": user, "password": password})[
            "access_token"]

    def call(self, method: str, path: str, body=None, raw: bytes | None = None,
             content_type: str = "application/json", allow: tuple = ()):
        """The answer's JSON; `None` for a status in `allow`, an exit for any other
        failure."""
        data = raw if raw is not None else (None if body is None else json.dumps(body).encode())
        request = urllib.request.Request(self.base + path, data=data, method=method)
        request.add_header("content-type", content_type)
        if self.token:
            request.add_header("authorization", f"Bearer {self.token}")
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                return json.loads(response.read() or b"{}")
        except urllib.error.HTTPError as error:
            if error.code in allow:
                return None
            detail = error.read().decode(errors="replace")
            sys.exit(f"{method} {path} failed: {error.code} {detail}")

    def items(self, path: str, **filters) -> list:
        """Every row of the listing, all its pages."""
        only = "".join(f"&filter[{k}]={urllib.parse.quote(str(v))}" for k, v in filters.items())
        rows: list = []
        while True:
            got = self.call("GET", f"{path}?page={len(rows) // PAGE_SIZE}&page_size={PAGE_SIZE}{only}")
            page = got.get("items", [])
            rows += page
            if len(page) < PAGE_SIZE or len(rows) >= got.get("total", 0):
                return rows

    def find(self, path: str, field: str, value: str):
        return next((r for r in self.items(path, **{field: value}) if r.get(field) == value), None)

    def ensure(self, path: str, field: str, value: str, body: dict) -> dict:
        found = self.find(path, field, value)
        if found:
            return found
        print(f"  making {path} {value}")
        return self.call("POST", path, body)


def multipart(field: str, filename: str, payload: bytes,
              fields: dict | None = None) -> tuple[bytes, str]:
    boundary = uuid.uuid4().hex
    head = "".join(f"--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n"
                   for k, v in (fields or {}).items())
    head += (f"--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; "
             f"filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n")
    return head.encode() + payload + f"\r\n--{boundary}--\r\n".encode(), \
        f"multipart/form-data; boundary={boundary}"


def background(api: Api, seed: dict, folder: Path) -> dict:
    """The seed's map, its drawing published as a new version when it changed.

    The server refuses a drawing this map already holds (409), so the same drawing
    publishes once; a seed drawn again on the same map is published once more and
    becomes its newest version. The newest version is the one the seed's solution
    pins."""
    map_row = api.ensure("/maps", "name", seed["map"], {"name": seed["map"]})
    drawing = seed["background"]
    body, content_type = multipart("file", drawing["file"], (folder / drawing["file"]).read_bytes())
    staged = api.call("POST", "/map-imports", raw=body, content_type=content_type)
    job = api.call("POST", f"/maps/{map_row['id']}/versions", {
        "import_id": staged["import_id"],
        "source_filename": drawing["file"],
        "layer_mapping": [{"layer": k, "semantic": v} for k, v in drawing["layers"].items()],
        "crs": {"unit_scale": drawing["unit_scale"], "origin_x": 0.0, "origin_y": 0.0,
                "y_axis_down": False, "rotation_deg": 0.0},
    }, allow=(409,))
    if job is None:
        return map_row
    print(f"  publishing the background ({len(staged['layers'])} layers)")
    # A 300-robot site's drawing renders some 12,000 tiles, about three minutes.
    for _ in range(1200):
        state = api.call("GET", f"/maps/{map_row['id']}/version-jobs/{job['id']}")
        if state["status"] == "completed":
            return map_row
        if state["status"] == "failed":
            sys.exit(f"background publish failed: {state.get('error')}")
        time.sleep(0.5)
    sys.exit("the background did not publish within 10 minutes")


def protocols(api: Api) -> dict:
    """Standard protocol ids by (template, medium)."""
    return {(p["template"], p["medium"]): p["id"]
            for p in api.items("/protocols", is_system="true")}


def units(api: Api, seed: dict) -> dict:
    """Every unit by placement id: its row, made with its ports when missing."""
    standard = protocols(api)
    types = {}
    for t in seed["equipment_types"]:
        row = api.ensure("/equipment-types", "name", t["name"], t["body"])
        types[t["name"]] = take_models(api, row, t["body"])
    made = {}
    for unit in seed["equipment"]:
        type_row = types[unit["equipment_type"]]
        found = next((r for r in api.items("/equipments", name=unit["name"])
                      if r["name"] == unit["name"] and r["type_id"] == type_row["id"]), None)
        if not found:
            ports = []
            for port in unit["ports"]:
                made_port = {"id": port["id"], "contact_offset": port["contact_offset"]}
                if port["protocol"] is None:
                    ports.append(made_port)
                    continue
                key = (port["protocol"]["template"], port["protocol"]["medium"])
                if key not in standard:
                    sys.exit(f"no standard protocol {key} — the seed migrations did not run")
                ports.append(made_port | {"direct_comm": {"protocol_id": standard[key]}})
            found = api.call("POST", "/equipments",
                             {"name": unit["name"], "type_id": type_row["id"], "ports": ports})
        made[unit["placement"]] = found
    print(f"  {len(made)} units of {len(types)} types")
    return made


def bring_shared(what: str, name: str, fields: list, update_shared: bool) -> bool:
    """Whether to bring a row the seeds share (a payload, a robot model) to this
    seed's values where `fields` differ: only when asked. Every solution that
    names the row takes the change, a live one at once, so a seed loaded beside
    another must not rewrite what the other runs with; the load stops instead."""
    if update_shared:
        print(f"  updating {what} {name} ({', '.join(fields)}): every solution that uses it"
              " takes the change")
        return True
    sys.exit(f"{what} {name} differs from the bundle in {', '.join(fields)}: other seeds share"
             " it, and a live solution that uses it would take the change at once. Rerun with"
             " --update-shared to bring it to this seed's values.")


def differing(ours, theirs, at: str = "") -> list:
    """The paths at which `theirs` does not hold what `ours` holds, as `within`
    judges."""
    if isinstance(ours, dict):
        if not isinstance(theirs, dict):
            return [at or "."]
        return [path for k, v in ours.items()
                for path in (differing(v, theirs[k], f"{at}.{k}") if k in theirs
                             else [f"{at}.{k}"])]
    if isinstance(ours, list):
        if not isinstance(theirs, list) or len(ours) != len(theirs):
            return [at or "."]
        return [path for i, (a, b) in enumerate(zip(ours, theirs))
                for path in differing(a, b, f"{at}[{i}]")]
    return [] if within(ours, theirs) else [at or "."]


def over(row, ours):
    """`ours` laid over `row`, as an update of the row sends it: the update replaces
    the whole row, so what the bundle does not name — a value another seed or an
    operator set, a key of a nested map — goes back as it was. A list the bundle
    names is taken whole."""
    if not (isinstance(row, dict) and isinstance(ours, dict)):
        return ours
    return {**row, **{k: over(row.get(k), v) for k, v in ours.items()}}


def payloads(api: Api, seed: dict, update_shared: bool = False) -> dict:
    """Every payload's id by name, made when missing: the gate loads robots by
    them. One that differs from the seed is shared with another seed and is left
    as it is unless `update_shared` (see `bring_shared`)."""
    made = {}
    for p in seed["payloads"]:
        row = api.ensure("/payloads", "name", p["name"], p["body"])
        fields = differing(p["body"], row)
        if fields and bring_shared("payload", p["name"], fields, update_shared):
            row = api.call("PUT", f"/payloads/{row['id']}", over(row, p["body"]))
        made[p["name"]] = row["id"]
    print(f"  {len(made)} payloads")
    return made


def swap_model_stand_ins(overlay: dict, seed: dict) -> None:
    """Names each model in the wait spots', wait zones' and charger types' model
    lists by the id Solution gave it, in place of the stand-in the generator wrote
    (ADR-104). A bundle from before the lists carries no stand-ins and is left as it
    is. A charger's list takes registered models alone, so a stand-in no model of the
    bundle carries leaves it."""
    ids = {m["stand_in"]: m["id"] for m in seed["robot_models"] if "stand_in" in m}
    for item in overlay.get("nodes", []) + overlay.get("zones", []):
        if "wait_models" in item:
            item["wait_models"] = [ids.get(model, model) for model in item["wait_models"]]
    for kind in seed.get("equipment_types", []):
        spec = kind["body"].get("spec", {})
        if "charge_models" in spec:
            spec["charge_models"] = [ids[model] for model in spec["charge_models"] if model in ids]


def take_models(api: Api, row: dict, body: dict) -> dict:
    """Adds this seed's robot models to the list of a charger type made before, beside
    those it holds: a type the seed finds is left as it is otherwise, and a model its
    list leaves out would never charge there."""
    ours = body.get("spec", {}).get("charge_models", [])
    held = (row.get("spec") or {}).get("charge_models")
    missing = [model for model in ours if model not in (held or [])]
    if not missing:
        return row
    print(f"  adding this seed's robot models to /equipment-types {row['name']}")
    return api.call("PUT", f"/equipment-types/{row['id']}",
                    over(row, {"spec": {"charge_models": (held or []) + missing}}))


def robots(api: Api, seed: dict, payload_ids: dict, updated: list,
           update_shared: bool = False) -> list:
    """The robot assignments: each model's robots, made when missing. A model's
    slots take the payloads the bundle names for it, added to those its row
    already takes: other seeds share the model, and their payloads stay. A model
    whose other values differ from the bundle is left as it is unless
    `update_shared` (see `bring_shared`). A model changed here has its name added
    to `updated`."""
    models = {}
    for m in seed["robot_models"]:
        ours = [payload_ids[name] for name in m["payloads"]]
        body = json.loads(json.dumps(m["body"]))
        values = json.loads(json.dumps(body))
        row = api.find("/robot-models", "name", m["name"])
        held = ((row or {}).get("payload_slots") or {}).get("cells") or []
        for i, cell in enumerate(body["payload_slots"]["cells"]):
            kept = held[i].get("payload_ids", []) if i < len(held) else []
            cell["payload_ids"] = kept + [p for p in ours if p not in kept]
        if row is None:
            row = api.ensure("/robot-models", "name", m["name"], body)
        else:
            for cell in values["payload_slots"]["cells"]:
                cell.pop("payload_ids", None)
            fields = differing(values, row)
            if fields:
                bring_shared("/robot-models", m["name"], fields, update_shared)
            elif not within(body, row):
                print(f"  adding this seed's payloads to /robot-models {m['name']}")
            if fields or not within(body, row):
                api.call("PUT", f"/robot-models/{row['id']}", over(row, body))
                row = api.call("GET", f"/robot-models/{row['id']}")
                updated.append(m["name"])
        models[m["name"]] = row
        m["id"] = row["id"]
    by_model: dict[str, list] = {}
    for robot in seed["robots"]:
        model = models[robot["model"]]
        row = api.ensure("/robot-instances", "serial_number", robot["serial"],
                         {"model_id": model["id"], "serial_number": robot["serial"]})
        if row["model_id"] != model["id"]:
            sys.exit(f"robot {robot['serial']} exists under another model")
        by_model.setdefault(model["id"], []).append(row["id"])
        robot["id"] = row["id"]
    print(f"  {sum(len(v) for v in by_model.values())} robots of {len(models)} models")
    return [{"model_id": m, "instances": ids} for m, ids in by_model.items()]


def roster(seed: dict, folder: Path):
    """The drive simulator's roster of the seed's robots, `roster.toml` in `folder`:
    each robot by the id Solution gave it, with its simulated model, its start and
    its model's body, from the same model Solution is given, for the simulated
    world to place (ADR-101). The stack adds the fleet's broker, a data folder and
    the certificates (`run-local-stack.ps1 -Conduit -Roster`)."""
    bodies = {m["name"]: m["body"] for m in seed["robot_models"]}
    lines = [f"# The {seed['seed']} robots for robot-sim, written by deploy/seed_reference.py.\n"]
    for robot in seed["robots"]:
        x, y, theta = robot["pose"]
        lines.append(f"\n# {robot['serial']} at {robot['node']}\n[[robots]]\n"
                     f"id = \"{robot['id']}\"\n")
        if robot.get("sim_model"):
            lines.append(f"model = \"{robot['sim_model']}\"\n")
        lines.append(f"start = {{ x = {x!r}, y = {y!r}, theta = {theta!r} }}\n")
        body = bodies[robot["model"]]
        lines.append(f"body = {{ length_m = {body['depth_mm'] / 1000!r}, "
                     f"width_m = {body['width_mm'] / 1000!r} }}\n")
        # Left out, robot-sim and Solution both take the same 0.3 m.
        if "field_side_margin_mm" in body:
            lines.append(f"side_margin_m = {body['field_side_margin_mm'] / 1000!r}\n")
    path = folder / "roster.toml"
    path.write_text("".join(lines), encoding="utf-8", newline="\n")
    print(f"  wrote the roster of {len(seed['robots'])} robots to {path}")


def fleet_install(api: Api, seed: dict, fleet_url: str, key: Path) -> dict:
    """The seed's own fleet install on this host, made once under the seed's package
    and pointed at `fleet_url`. Its release is signed with `key`."""
    host = socket.gethostname()
    package_name = f"{seed['seed']}-fleet"
    found = next((i for i in api.items("/sw-instances")
                  if i.get("host_name", "").lower() == host.lower()
                  and i.get("package_name") == package_name), None)
    if found and found.get("service_url") == fleet_url:
        return found
    if found:
        # A stack started again under the other TLS posture. The update replaces
        # the whole row, so the rest goes back as it was.
        print(f"  pointing {package_name} at {fleet_url} (was {found.get('service_url')})")
        keep = ("artifact_id", "host_name", "host_address", "host_kind", "organization_id",
                "agent_instance_id", "source", "state", "installed_at", "last_seen_at",
                "console_url")
        return api.call("PUT", f"/sw-instances/{found['id']}",
                        {**{k: found.get(k) for k in keep}, "service_url": fleet_url})
    package = api.ensure("/sw-packages", "name", package_name,
                         {"name": package_name, "target_device_type": "server"})
    release = next(iter(api.items("/sw-releases", package_id=package["id"])), None)
    if not release:
        release = upload_release(api, package, key)
    artifacts = api.call("GET", f"/sw-releases/{release['id']}").get("artifacts") or []
    if not artifacts:
        sys.exit(f"release {release['id']} has no artifact")
    print(f"  making the fleet install {package_name} on {host} -> {fleet_url}")
    return api.call("POST", "/sw-instances", {
        "artifact_id": artifacts[0]["id"], "host_name": host, "host_address": "127.0.0.1",
        "state": "Running", "service_url": fleet_url,
    })


def upload_release(api: Api, package: dict, key: Path) -> dict:
    """A stand-in release of `package`, signed with the OTA key of the Solution it goes
    to: an install stands on a release's artifact."""
    signer = next((p for build in ("debug", "release") for suffix in (".exe", "")
                   if (p := REPO / "target" / build / f"solution-sign-package{suffix}").exists()), None)
    if not signer or not key.exists():
        sys.exit("signing the fleet release needs a built stack: run deploy/run-local-stack.ps1 once")
    stand_in = key.parent / f"{package['name']}.bin"
    # Solution refuses a second release of the same bytes, so the stand-in names its
    # package.
    stand_in.write_bytes(f"a stand-in for the {package['name']} build, so a live solution "
                         "can name an install\n".encode())
    signed = subprocess.run([str(signer), "sign", "--key", str(key), str(stand_in)],
                            capture_output=True, text=True, check=True).stdout
    signature = next(line.split(":", 1)[1].strip() for line in signed.splitlines()
                     if line.startswith("signature:"))
    print(f"  uploading release 0.1.0 of {package['name']}")
    body, content_type = multipart("file", stand_in.name, stand_in.read_bytes(), {
        "package_id": package["id"], "version": "0.1.0", "os": "windows",
        "signature": signature})
    api.call("POST", "/sw-releases", raw=body, content_type=content_type)
    return next(iter(api.items("/sw-releases", package_id=package["id"])))


def solution(api: Api, seed: dict, map_row: dict, overlay: dict, assignments: list,
             install: dict, declared: list, models_changed: bool = False) -> dict:
    """The seed's solution: a draft made or found, pinned to the newest background and
    given the overlay, the robots, the payloads it declares and the bundle's policy
    (every site option written out, so a run's solution says what it ran with). A
    live one that holds all of these is left as it is; one that differs, or whose robot models were just
    updated, is copied into a fresh draft of the same name, which takes over when
    promoted: promotion judges the models again and the fleet takes them at start."""
    named = [s for s in api.items("/solutions", name=seed["solution"])
             if s["name"] == seed["solution"] and s["lifecycle"] != "retired"]
    draft = next((s for s in named if s["lifecycle"] == "draft"), None)
    newest = newest_version(api, map_row)
    policy = seed.get("policy")
    if not draft and named:
        held = named[0]
        if not models_changed and holds(api, held, newest, overlay, assignments, declared,
                                        policy):
            print(f"  {seed['solution']} is already {held['lifecycle']} as the bundle has it;"
                  " left as it is")
            return held
        print(f"  {seed['solution']} is {held['lifecycle']} and the bundle differs:"
              " drawing a fresh draft from it")
        draft = api.call("POST", f"/solutions/{held['id']}/clone", {"name": seed["solution"]})
    # A draft never names a live fleet: under an earlier live seed it names none and
    # takes that one's install over when promoted.
    owner = live_owner(api, install, None)
    if not draft:
        body = {"name": seed["solution"], "map_id": map_row["id"], "payload_ids": declared}
        if policy is not None:
            body["policy_json"] = policy
        if not owner:
            body["fleet_sw_instance_id"] = install["id"]
        print(f"  making solution {seed['solution']}")
        draft = api.call("POST", "/solutions", body)
    elif not owner and draft.get("fleet_sw_instance_id") != install["id"]:
        print(f"  pointing {seed['solution']} at its fleet install")
        api.call("PUT", f"/solutions/{draft['id']}/fleet", {
            "fleet_sw_instance_id": install["id"],
            "fleet_backup_sw_instance_id": draft.get("fleet_backup_sw_instance_id")})
    stale_pin = draft.get("map_version_id") != newest
    stale_policy = policy is not None and not same_policy(policy, draft.get("policy_json"))
    if sorted(draft.get("payload_ids") or []) != sorted(declared) or stale_pin or stale_policy:
        # The update replaces the definition, so the rest goes back as it was.
        print(f"  declaring {len(declared)} payloads on {seed['solution']}"
              + (" and pinning the newest background" if stale_pin else "")
              + (" and setting the bundle's policy" if stale_policy else ""))
        keep = ("name", "robot_assignments", "policy_json", "sw_package_ids",
                "work_instruction_ids", "job_template_ids", "organization_id",
                "sim_order_sw_instance_id", "sim_robot_sw_instance_id")
        api.call("PUT", f"/solutions/{draft['id']}",
                 {**{k: draft.get(k) for k in keep}, "payload_ids": declared,
                  "map_version_id": newest,
                  **({"policy_json": policy} if policy is not None else {})})
    api.call("PUT", f"/solutions/{draft['id']}/overlay", {"data": overlay})
    api.call("PUT", f"/solutions/{draft['id']}/robot-assignments",
             {"robot_assignments": assignments})
    return api.call("GET", f"/solutions/{draft['id']}")


def newest_version(api: Api, map_row: dict):
    """The id of the map's newest background version."""
    items = api.call("GET", f"/maps/{map_row['id']}/versions?page=0&page_size=1"
                            "&sort=version_no:desc").get("items", [])
    return items[0]["id"] if items else None


def same_policy(ours: dict, theirs) -> bool:
    """Whether a solution's policy is the bundle's, key for key both ways: a key the
    solution holds beyond the bundle's is a difference too."""
    return within(ours, theirs) and within(theirs, ours)


def holds(api: Api, sol: dict, newest, overlay: dict, assignments: list,
          declared: list, policy: dict | None = None) -> bool:
    """Whether `sol` already pins the newest background and holds the bundle's
    overlay, robots, payloads and policy."""
    if sol.get("map_version_id") != newest:
        return False
    if policy is not None and not same_policy(policy, sol.get("policy_json")):
        return False
    if sorted(sol.get("payload_ids") or []) != sorted(declared):
        return False
    if not within(assignments, sol.get("robot_assignments")):
        return False
    return within(overlay, api.call("GET", f"/solutions/{sol['id']}/overlay").get("data"))


def within(ours, theirs) -> bool:
    """Whether every value `ours` holds is in `theirs`: the server dresses what it reads
    back (a placement carries its unit's and type's facts), so keys it adds are not a
    difference."""
    if isinstance(ours, dict):
        return isinstance(theirs, dict) and all(
            k in theirs and within(v, theirs[k]) for k, v in ours.items())
    if isinstance(ours, list):
        return isinstance(theirs, list) and len(ours) == len(theirs) and all(
            within(a, b) for a, b in zip(ours, theirs))
    if isinstance(ours, float) or isinstance(theirs, float):
        return isinstance(theirs, (int, float)) and abs(ours - theirs) < 1e-9
    return ours == theirs


def live_owner(api: Api, install: dict, except_id):
    return next((s for s in api.items("/solutions") if s["lifecycle"] == "live"
                 and s.get("fleet_sw_instance_id") == install["id"] and s["id"] != except_id),
                None)


def stop(api: Api, sol: dict, why: str):
    print(f"  stopping {sol['name']}, {why}")
    api.call("POST", f"/solutions/{sol['id']}/stop", {})
    for _ in range(120):
        if api.call("GET", f"/solutions/{sol['id']}").get("state") == "Stopped":
            return
        time.sleep(0.5)
    sys.exit(f"{sol['name']} did not stop within 60 s")


def promote(api: Api, sol: dict, install: dict) -> bool:
    # An earlier live seed on this background lets go of the install it hands over.
    owner = live_owner(api, install, sol["id"])
    if owner and owner.get("state") != "Stopped":
        stop(api, owner, "which holds the fleet")
    result = api.call("POST", f"/solutions/{sol['id']}/promote", {})
    for check in result.get("gate", {}).get("checks", []):
        detail = f" — {check['detail']}" if check.get("detail") else ""
        print(f"    {check['status']:<8} {check['key']}{detail}")
    return bool(result.get("promoted"))


def start(api: Api, sol: dict, install: dict):
    """Starts `sol` once nothing else runs on its fleet: the server keeps one running
    solution per install, and another seed's install here names the
    same fleet process."""
    addresses = {i["id"]: i.get("service_url") for i in api.items("/sw-instances")}
    for other in api.items("/solutions"):
        if other["id"] != sol["id"] and other.get("state") not in (None, "Stopped") \
                and addresses.get(other.get("fleet_sw_instance_id")) == install["service_url"]:
            stop(api, other, "which runs on the same fleet")
    # A live solution runs as `Running(Live)`.
    if not api.call("GET", f"/solutions/{sol['id']}").get("state", "").startswith("Running"):
        print(f"  starting {sol['name']}")
        api.call("POST", f"/solutions/{sol['id']}/start", {})


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("folder", type=Path, help="the folder solution-seed wrote")
    parser.add_argument("--solution", default="http://127.0.0.1:8080")
    parser.add_argument("--user", default="developer")
    parser.add_argument("--password", default="developer")
    parser.add_argument("--fleet", help="the fleet's gRPC address the seed's install names "
                        "(default: 127.0.0.1:21061 under the Solution URL's scheme)")
    parser.add_argument("--signing-key", type=Path,
                        default=REPO / "storages" / "local-stack" / "ota-signing.key",
                        help="the OTA key whose public half the Solution holds (default: the local stack's)")
    parser.add_argument("--promote", action="store_true", help="promote the seed when it is in")
    parser.add_argument("--start", action="store_true", help="start the seed once it is live")
    parser.add_argument("--update-shared", action="store_true",
                        help="bring payloads and robot models other seeds share to this seed's"
                             " values where they differ (every solution using them takes it)")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)

    seed = json.loads((args.folder / "bundle.json").read_text(encoding="utf-8"))
    if seed.get("schema") != 2:
        sys.exit(f"bundle schema {seed.get('schema')} is not the one this loader reads (2)")
    overlay = json.loads((args.folder / seed["overlay"]).read_text(encoding="utf-8"))
    api = Api(args.solution, args.user, args.password)
    print(f"putting {seed['seed']} into {args.solution}")
    fleet_url = args.fleet or f"{urllib.parse.urlsplit(args.solution).scheme}://127.0.0.1:21061"
    install = fleet_install(api, seed, fleet_url, args.signing_key)
    map_row = background(api, seed, args.folder)
    payload_ids = payloads(api, seed, args.update_shared)
    updated: list = []
    assignments = robots(api, seed, payload_ids, updated, args.update_shared)
    # The charger types list the models, so the models come first.
    swap_model_stand_ins(overlay, seed)
    made = units(api, seed)
    stand_ins = {u["stand_in"]: made[u["placement"]]["id"] for u in seed["equipment"]}
    for placement in overlay["equipments"]:
        placement["equipment_id"] = stand_ins[placement["equipment_id"]]
    roster(seed, args.folder)
    sol = solution(api, seed, map_row, overlay, assignments, install,
                   list(payload_ids.values()), models_changed=bool(updated))
    print(f"solution {sol['name']} ({sol['id']}) is {sol['lifecycle']}")
    if args.promote and sol["lifecycle"] == "draft":
        if not promote(api, sol, install):
            print("promotion refused")
            return 1
        print("promoted")
        sol = api.call("GET", f"/solutions/{sol['id']}")
    if args.start:
        if sol["lifecycle"] != "live":
            sys.exit(f"{sol['name']} is {sol['lifecycle']}: promote it before starting")
        start(api, sol, install)
        print(f"{sol['name']} started")
    return 0


if __name__ == "__main__":
    sys.exit(main())
