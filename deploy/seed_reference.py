"""Puts a reference seed into Solution over its REST API, and promotes it (ADR-100).

Reads the folder `solution-seed` wrote (bundle.json, overlay.json, background.dxf)
and puts in, in order, what a person would through the console: the background
as a drawing import with its layer semantics, the robot models and robots, the
equipment types and units with each port's standard protocol, then a solution on
that background with the overlay (each placement's stand-in id swapped for its
unit's) and the robots assigned. Every row is found by its name before it is
made, so running again changes nothing; a unit is found by its tag and its type,
whose name carries the seed's.

`--promote` stops the live solution holding this host's fleet install, promotes
the seed and prints the gate's checks: the server's promotion is the verdict on
the seed, the generator's own checks the quick one. A live seed is not drawn
again; promote it under a fresh draft by deleting the draft first.

Needs the stack up and a fleet install on this host (deploy/seed-protocol-port.ps1
makes one):

  cargo run -p probe-solution-server --bin solution-seed -- \\
      data/reference_seeds/secondary_battery_050.toml --out storages/seeds/secondary_battery_050
  python deploy/seed_reference.py storages/seeds/secondary_battery_050 --promote

Exit 0 = everything put in (and, with --promote, promoted).
"""

import argparse
import json
import socket
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from pathlib import Path

PAGE = "page=0&page_size=500"


class Api:
    """The Solution REST API, signed in."""

    def __init__(self, base: str, user: str, password: str):
        self.base = base.rstrip("/") + "/api/v1"
        self.token = None
        self.token = self.call("POST", "/auth/login", {"username": user, "password": password})[
            "access_token"]

    def call(self, method: str, path: str, body=None, raw: bytes | None = None,
             content_type: str = "application/json"):
        data = raw if raw is not None else (None if body is None else json.dumps(body).encode())
        request = urllib.request.Request(self.base + path, data=data, method=method)
        request.add_header("content-type", content_type)
        if self.token:
            request.add_header("authorization", f"Bearer {self.token}")
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                return json.loads(response.read() or b"{}")
        except urllib.error.HTTPError as error:
            detail = error.read().decode(errors="replace")
            sys.exit(f"{method} {path} failed: {error.code} {detail}")

    def items(self, path: str, **filters) -> list:
        query = PAGE + "".join(
            f"&filter[{k}]={urllib.parse.quote(str(v))}" for k, v in filters.items())
        return self.call("GET", f"{path}?{query}").get("items", [])

    def find(self, path: str, field: str, value: str):
        return next((r for r in self.items(path, **{field: value}) if r.get(field) == value), None)

    def ensure(self, path: str, field: str, value: str, body: dict) -> dict:
        found = self.find(path, field, value)
        if found:
            return found
        print(f"  making {path} {value}")
        return self.call("POST", path, body)


def multipart(field: str, filename: str, payload: bytes) -> tuple[bytes, str]:
    boundary = uuid.uuid4().hex
    head = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; "
            f"filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n").encode()
    return head + payload + f"\r\n--{boundary}--\r\n".encode(), \
        f"multipart/form-data; boundary={boundary}"


def background(api: Api, seed: dict, folder: Path) -> dict:
    """The seed's map, its drawing published once."""
    map_row = api.ensure("/maps", "name", seed["map"], {"name": seed["map"]})
    if api.call("GET", f"/maps/{map_row['id']}/versions?page=0&page_size=1").get("items"):
        return map_row
    drawing = seed["background"]
    body, content_type = multipart("file", drawing["file"], (folder / drawing["file"]).read_bytes())
    staged = api.call("POST", "/map-imports", raw=body, content_type=content_type)
    print(f"  publishing the background ({len(staged['layers'])} layers)")
    job = api.call("POST", f"/maps/{map_row['id']}/versions", {
        "import_id": staged["import_id"],
        "source_filename": drawing["file"],
        "layer_mapping": [{"layer": k, "semantic": v} for k, v in drawing["layers"].items()],
        "crs": {"unit_scale": drawing["unit_scale"], "origin_x": 0.0, "origin_y": 0.0,
                "y_axis_down": False, "rotation_deg": 0.0},
    })
    for _ in range(240):
        state = api.call("GET", f"/maps/{map_row['id']}/version-jobs/{job['id']}")
        if state["status"] == "completed":
            return map_row
        if state["status"] == "failed":
            sys.exit(f"background publish failed: {state.get('error')}")
        time.sleep(0.5)
    sys.exit("the background did not publish within 2 minutes")


def protocols(api: Api) -> dict:
    """Standard protocol ids by (template, medium)."""
    return {(p["template"], p["medium"]): p["id"]
            for p in api.items("/protocols", is_system="true")}


def units(api: Api, seed: dict) -> dict:
    """Every unit by placement id: its row, made with its ports when missing."""
    standard = protocols(api)
    types = {}
    for t in seed["equipment_types"]:
        types[t["name"]] = api.ensure("/equipment-types", "name", t["name"], t["body"])
    made = {}
    for unit in seed["equipment"]:
        type_row = types[unit["equipment_type"]]
        found = next((r for r in api.items("/equipments", name=unit["name"])
                      if r["name"] == unit["name"] and r["type_id"] == type_row["id"]), None)
        if not found:
            ports = []
            for port in unit["ports"]:
                key = (port["protocol"]["template"], port["protocol"]["medium"])
                if key not in standard:
                    sys.exit(f"no standard protocol {key} — the seed migrations did not run")
                ports.append({"id": port["id"], "direct_comm": {"protocol_id": standard[key]},
                              "contact_offset": port["contact_offset"]})
            found = api.call("POST", "/equipments",
                             {"name": unit["name"], "type_id": type_row["id"], "ports": ports})
        made[unit["placement"]] = found
    print(f"  {len(made)} units of {len(types)} types")
    return made


def robots(api: Api, seed: dict) -> list:
    """The robot assignments: each model's robots, made when missing."""
    models = {m["name"]: api.ensure("/robot-models", "name", m["name"], m["body"])
              for m in seed["robot_models"]}
    by_model: dict[str, list] = {}
    for robot in seed["robots"]:
        model = models[robot["model"]]
        row = api.ensure("/robot-instances", "serial_number", robot["serial"],
                         {"model_id": model["id"], "serial_number": robot["serial"]})
        if row["model_id"] != model["id"]:
            sys.exit(f"robot {robot['serial']} exists under another model")
        by_model.setdefault(model["id"], []).append(row["id"])
    print(f"  {sum(len(v) for v in by_model.values())} robots of {len(models)} models")
    return [{"model_id": m, "instances": ids} for m, ids in by_model.items()]


def fleet_install(api: Api) -> dict:
    """This host's fleet install, which a live solution names."""
    host = socket.gethostname()
    found = next((i for i in api.items("/sw-instances")
                  if i.get("host_name", "").lower() == host.lower() and i.get("service_url")),
                 None)
    if not found:
        sys.exit(f"no fleet install on {host}: run deploy/seed-protocol-port.ps1 once to make one")
    return found


def solution(api: Api, seed: dict, map_row: dict, overlay: dict, assignments: list,
             install: dict) -> dict:
    named = [s for s in api.items("/solutions", name=seed["solution"])
             if s["name"] == seed["solution"] and s["lifecycle"] != "retired"]
    draft = next((s for s in named if s["lifecycle"] == "draft"), None)
    if not draft and named:
        print(f"  {seed['solution']} is already {named[0]['lifecycle']}; left as it is")
        return named[0]
    if not draft:
        owner = live_owner(api, install, None)
        body = {"name": seed["solution"], "map_id": map_row["id"]}
        if not owner:
            body["fleet_sw_instance_id"] = install["id"]
        print(f"  making solution {seed['solution']}")
        draft = api.call("POST", "/solutions", body)
    api.call("PUT", f"/solutions/{draft['id']}/overlay", {"data": overlay})
    api.call("PUT", f"/solutions/{draft['id']}/robot-assignments",
             {"robot_assignments": assignments})
    return api.call("GET", f"/solutions/{draft['id']}")


def live_owner(api: Api, install: dict, except_id):
    return next((s for s in api.items("/solutions") if s["lifecycle"] == "live"
                 and s.get("fleet_sw_instance_id") == install["id"] and s["id"] != except_id),
                None)


def promote(api: Api, sol: dict, install: dict) -> bool:
    owner = live_owner(api, install, sol["id"])
    if owner and owner.get("state") != "Stopped":
        print(f"  stopping {owner['name']}, which holds the fleet")
        api.call("POST", f"/solutions/{owner['id']}/stop", {})
        for _ in range(120):
            if api.call("GET", f"/solutions/{owner['id']}").get("state") == "Stopped":
                break
            time.sleep(0.5)
        else:
            sys.exit(f"{owner['name']} did not stop within 60 s")
    result = api.call("POST", f"/solutions/{sol['id']}/promote", {})
    for check in result.get("gate", {}).get("checks", []):
        detail = f" — {check['detail']}" if check.get("detail") else ""
        print(f"    {check['status']:<8} {check['key']}{detail}")
    return bool(result.get("promoted"))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("folder", type=Path, help="the folder solution-seed wrote")
    parser.add_argument("--solution", default="http://127.0.0.1:8080")
    parser.add_argument("--user", default="developer")
    parser.add_argument("--password", default="developer")
    parser.add_argument("--promote", action="store_true", help="promote the seed when it is in")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)

    seed = json.loads((args.folder / "bundle.json").read_text(encoding="utf-8"))
    if seed.get("schema") != 1:
        sys.exit(f"bundle schema {seed.get('schema')} is not the one this loader reads (1)")
    overlay = json.loads((args.folder / seed["overlay"]).read_text(encoding="utf-8"))
    api = Api(args.solution, args.user, args.password)
    print(f"putting {seed['seed']} into {args.solution}")
    install = fleet_install(api)
    map_row = background(api, seed, args.folder)
    made = units(api, seed)
    stand_ins = {u["stand_in"]: made[u["placement"]]["id"] for u in seed["equipment"]}
    for placement in overlay["equipments"]:
        placement["equipment_id"] = stand_ins[placement["equipment_id"]]
    assignments = robots(api, seed)
    sol = solution(api, seed, map_row, overlay, assignments, install)
    print(f"solution {sol['name']} ({sol['id']}) is {sol['lifecycle']}")
    if args.promote and sol["lifecycle"] == "draft":
        if not promote(api, sol, install):
            print("promotion refused")
            return 1
        print("promoted")
    return 0


if __name__ == "__main__":
    sys.exit(main())
