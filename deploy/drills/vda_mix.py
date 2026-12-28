"""Turns part of a seed's robots into VDA 5050 robots, for a run that mixes them with the site's own.

Two steps, with the seed brought into Solution between them:

    python deploy/drills/vda_mix.py bundle <seed folder> <new folder> --robots 20 [--seed 1] \\
        [--open-chargers EL-CHG-01,EL-CHG-02] [--switched-chargers EL-CHG-03]
    python deploy/seed_reference.py <new folder> --promote ...
    python deploy/drills/vda_mix.py rosters <new folder>/roster.toml --map <map id> \\
        --sim <robot-sim roster> --vda <vda-robot roster> [--behaviours all] [--person-after 120] \\
        [--start-charges 28,32] [--drain-per-metre 0.015] [--charge-per-second 0.05] [--certs deploy/certs]

`bundle` copies the seed. In the copy each model that loses robots gets a twin,
`<model>_vda5050`, that declares the channel `vda5050` in place of `conduit`, has no
signal module, for the standard has no word of one, and is the same otherwise, and
waits wherever the model may. The robots taken are drawn with
`--seed` in proportion to their models and become new robots of the twin, `V-<serial>`,
at the same places: Solution keeps the originals, and the seed's own folder brings them
back. The solution keeps its name, so the mixed one takes the place of the live one when
promoted. A robot without a signal module charges only where the charger asks for no
signal: `--open-chargers` makes the ones named so, as units of a type of their own. The
robot charges at those by itself, and the fleet switches nothing. `--switched-chargers`
makes the ones named chargers without a protocol, which the fleet switches on and off.

`rosters` splits the roster that `seed_reference.py` wrote: the site's robots go to
robot-sim (`run-local-stack.ps1 -Conduit -Roster`), the others to `vda-robot-serve`.
`--map` is the map's id in Solution, which is what the fleet's orders call it.
`--behaviours` deals the things the standard lets a robot do differently out among
them, one set to a robot in turn: `none`, `all`, or some of the names in BEHAVIOURS.
`--person-after` has somebody end each pause at the robot after that many seconds,
whoever began it, on the robots whose behaviour has nobody at the panel: a pause the
fleet leaves to a person stands to the end of the run without.
`--start-charges` gives the first robots these charges in place of the roster's, %: one
under the policy's `low_soc` has a short run see a charge. The two rates put the
batteries on the clock of the site's own, which the seed's models set.
"""

import argparse
import json
import pathlib
import random
import re
import shutil
import sys
import tomllib

SUFFIX = "_vda5050"
PREFIX = "V-"
SIGNAL_MODULES = {"pio_ir", "pio_rf"}
NO_SIGNAL = {"template": "custom", "medium": "NONE"}

# Each is what one robot does differently, as keys of its entry in the roster of
# servers/vda-robot (RobotConfig says what they mean). The times are a site's, not a
# test's: a pause every ten minutes, a dead spot every five.
BEHAVIOURS = {
    "plain": "",
    "sparse": "state_interval_s = 30.0",
    "fixed_interval": "state_interval_s = 30.0\nminimum_state_interval_s = 30.0",
    "weak_radio": "drop_link = { after_s = 300.0, for_s = 10.0 }\nlose_order_every = 5",
    "panel": "panel = { pauses_after_s = 600.0, resumes_after_s = 20.0 }",
    "stubborn_panel": "panel = { pauses_after_s = 600.0, resumes_after_s = 20.0, yields = false }",
    "slow_to_act": "instant_action_phases = { waiting_s = 0.5, initializing_s = 0.5, running_s = 1.0 }",
    "refusing": "refuses = { startPause = 1, stopPause = 1, cancelOrder = 1 }",
    "keeps_its_list": 'lacks = ["clearInstantActions"]',
    "stops_at_nodes": "cancels_at_node = true",
    "no_curves": "trajectories = false",
    "hides_charge": "hide_charge = true",
    "intervened": 'person = { takes_over_after_s = 600.0, gives_back_after_s = 30.0, mode = "INTERVENED" }',
    "manual": 'person = { takes_over_after_s = 600.0, gives_back_after_s = 30.0, mode = "MANUAL" }',
    "driven_intervened": 'person = { takes_over_after_s = 180.0, gives_back_after_s = 10.0, '
                         'mode = "INTERVENED", drives_to = [] }',
    "driven_manual": 'person = { takes_over_after_s = 180.0, gives_back_after_s = 10.0, '
                     'mode = "MANUAL", drives_to = [] }',
}
# Where the person of a `driven_` behaviour leaves the robot: where its roster starts it,
# a place on the network that is its own.
NOWHERE = "drives_to = []"

ENTRY = re.compile(r"^\s*\[\[robots\]\]\s*$")
NAMED = re.compile(r"^# (\S+) at (\S+)\s*$")


def shares(sizes: dict[str, int], taken: int) -> dict[str, int]:
    """How many of `taken` robots each model gives, in proportion to its size, by
    largest remainder."""
    total = sum(sizes.values())
    if not 0 < taken <= total:
        raise ValueError(f"--robots must be 1 to {total}, the seed's robots")
    exact = {model: taken * size / total for model, size in sizes.items()}
    given = {model: int(e) for model, e in exact.items()}
    rest = sorted(exact, key=lambda model: given[model] - exact[model])
    for model in rest[:taken - sum(given.values())]:
        given[model] += 1
    return given


def mixed(bundle: dict, overlay: dict, taken: int, seed: int) -> list[str]:
    """Turns `taken` robots of `bundle` into VDA 5050 robots, in place, and lets their
    models wait in `overlay` where the models they come from may. Returns the serials
    of the robots taken."""
    if any(m["name"].endswith(SUFFIX) for m in bundle["robot_models"]):
        raise ValueError("the seed has VDA 5050 robots already: start from the seed's own folder")
    of_model: dict[str, list] = {}
    for robot in bundle["robots"]:
        of_model.setdefault(robot["model"], []).append(robot)
    drawn = random.Random(seed)
    serials = []
    twins = {}
    for model, count in shares({m: len(r) for m, r in of_model.items()}, taken).items():
        for robot in drawn.sample(of_model[model], count):
            serials.append(robot["serial"])
            robot["serial"] = PREFIX + robot["serial"]
            robot["model"] = model + SUFFIX
            # What robot-sim would run it as.
            robot.pop("sim_model", None)
            twins[model] = model + SUFFIX

    stand_ins = {}
    for row in [m for m in bundle["robot_models"] if m["name"] in twins]:
        twin = json.loads(json.dumps(row))
        twin["name"] = twin["body"]["name"] = twins[row["name"]]
        capabilities = twin["body"]["capabilities"]
        if "conduit" not in capabilities:
            raise ValueError(f"model {row['name']} does not declare conduit: {capabilities}")
        twin["body"]["capabilities"] = sorted({*capabilities, "vda5050"} - {"conduit", *SIGNAL_MODULES})
        if "stand_in" in row:
            twin["stand_in"] = f"5eed0000-0000-4000-9001-{len(stand_ins):012x}"
            stand_ins[row["stand_in"]] = twin["stand_in"]
        bundle["robot_models"].append(twin)
    for item in overlay.get("nodes", []) + overlay.get("zones", []):
        if "wait_models" in item:
            item["wait_models"] += [stand_ins[m] for m in item["wait_models"] if m in stand_ins]
    for kind in bundle.get("equipment_types", []):
        listed = kind["body"].get("spec", {}).get("charge_models")
        if listed is not None:
            listed += [stand_ins[m] for m in listed if m in stand_ins]

    # A model none of whose robots is left would stand on the solution unused.
    left = {r["model"] for r in bundle["robots"]}
    bundle["robot_models"] = [m for m in bundle["robot_models"] if m["name"] in left]
    return serials


def open_chargers(bundle: dict, names: list[str], switched: bool = False) -> None:
    """Has the chargers `names` of `bundle` ask for no signal, in place; `switched`, their
    ports carry no protocol at all, and the fleet switches them.

    Solution finds a unit by its tag and its type, so one that was there with a signal
    would be taken for it: each is of a new type, `<type>-open` or `<type>-switched`."""
    units = {u["name"]: u for u in bundle["equipment"]}
    types = {t["name"]: t for t in bundle["equipment_types"]}
    for name in names:
        unit = units.get(name)
        if not unit or types[unit["equipment_type"]]["body"]["kind"] != "Charger":
            raise ValueError(f"the seed has no charger {name}")
        kind = unit["equipment_type"] + ("-switched" if switched else "-open")
        if kind not in types:
            types[kind] = json.loads(json.dumps(types[unit["equipment_type"]]))
            types[kind]["name"] = types[kind]["body"]["name"] = kind
            bundle["equipment_types"].append(types[kind])
        unit["equipment_type"] = kind
        for port in unit["ports"]:
            port["protocol"] = None if switched else dict(NO_SIGNAL)


def entries(text: str) -> tuple[str, list[tuple[str, str]]]:
    """A roster's head, and each robot's serial with its lines as written."""
    head, robots, serial = [], [], None
    for line in text.splitlines(keepends=True):
        if named := NAMED.match(line):
            serial = named[1]
            robots.append((serial, [line]))
        elif robots:
            if ENTRY.match(line) and serial is None:
                raise ValueError("a robot without its `# <serial> at <node>` line")
            if ENTRY.match(line):
                serial = None
            robots[-1][1].append(line)
        elif ENTRY.match(line):
            raise ValueError("a robot without its `# <serial> at <node>` line")
        else:
            head.append(line)
    return "".join(head), [(name, "".join(lines)) for name, lines in robots]


def dealt(names: str) -> list[str]:
    """The behaviours `--behaviours` names, in the order they are dealt."""
    if names == "none":
        return ["plain"]
    if names == "all":
        return list(BEHAVIOURS)
    chosen = names.split(",")
    unknown = [n for n in chosen if n not in BEHAVIOURS]
    if unknown:
        raise ValueError(f"no behaviour {', '.join(unknown)}: there are {', '.join(BEHAVIOURS)}")
    return chosen


def value(lines: str, key: str) -> str | None:
    found = re.search(rf"^\s*{key}\s*=\s*(.+?)\s*$", lines, re.M)
    return found[1] if found else None


def vda_entry(serial: str, lines: str, map_id: str, behaviour: str, certs: pathlib.Path | None,
              person_after: float | None = None, start_charge: float | None = None,
              more: tuple[str, ...] = ()) -> str:
    """The robot of `lines` as an entry of a vda-robot roster."""
    robot_id = value(lines, "id")
    start = value(lines, "start")
    if not robot_id or not start:
        raise ValueError(f"{serial}: no id or no start")
    # The start's table with the map in it.
    start = re.sub(r"\s*\}$", f', map = "{map_id}" }}', start)
    out = [f"\n# {behaviour}", "[[robots]]", f"id = {robot_id}", f'serial_number = "{serial}"',
           f"start = {start}", f'maps = [{{ id = "{map_id}", version = "1" }}]']
    if start_charge is not None:
        out.append(f"start_charge = {start_charge:.1f}")
    elif soc := value(lines, "start_soc"):
        out.append(f"start_charge = {float(soc) * 100:.1f}")
    if certs:
        stem = (certs / f"robot-{robot_id.strip(chr(34)).replace('-', '')}").as_posix()
        out += [f'cert = "{stem}.crt"', f'key = "{stem}.key"']
    if text := BEHAVIOURS[behaviour]:
        place = ", ".join(f"{k} = {v}" for k, v in tomllib.loads(f"at = {value(lines, 'start')}")["at"].items()
                          if k in ("x", "y", "theta"))
        out.append(text.replace(NOWHERE, f"drives_to = [{{ {place} }}]"))
    if person_after is not None and "panel" not in BEHAVIOURS[behaviour]:
        out.append(f"panel = {{ resumes_after_s = {float(person_after)} }}")
    out += more
    return "\n".join(out) + "\n"


def split(text: str, map_id: str, broker: str, behaviours: list[str],
          certs: pathlib.Path | None, person_after: float | None = None,
          start_charges: tuple[float, ...] = (), more: tuple[str, ...] = ()) -> tuple[str, str, list[str]]:
    """The robot-sim roster and the vda-robot roster of `text`, and the ids of the
    robots of the second."""
    head, robots = entries(text)
    ours = [(s, lines) for s, lines in robots if not s.startswith(PREFIX)]
    theirs = [(s, lines) for s, lines in robots if s.startswith(PREFIX)]
    if not ours or not theirs:
        raise ValueError(f"{len(ours)} robots of the site and {len(theirs)} VDA 5050 robots: nothing to mix")
    fleet = f'# Written by deploy/drills/vda_mix.py.\n[fleet]\nbroker = "{broker}"\n'
    if certs:
        fleet += f'ca = "{(certs / "ca.crt").as_posix()}"\n'
    vda = fleet + "".join(
        vda_entry(s, lines, map_id, behaviours[i % len(behaviours)], certs, person_after,
                  start_charges[i] if i < len(start_charges) else None, more)
        for i, (s, lines) in enumerate(theirs))
    ids = [value(lines, "id").strip('"') for _, lines in theirs]
    return head + "".join(lines for _, lines in ours), vda, ids


def write(path: pathlib.Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


def make_bundle(args) -> None:
    if args.out.exists():
        raise ValueError(f"{args.out} is there already")
    bundle = json.loads((args.folder / "bundle.json").read_text(encoding="utf-8"))
    overlay = json.loads((args.folder / bundle["overlay"]).read_text(encoding="utf-8"))
    serials = mixed(bundle, overlay, args.robots, args.seed)
    opened, switched = ([n for n in names.split(",") if n] for names in (args.open_chargers, args.switched_chargers))
    if both := set(opened) & set(switched):
        raise ValueError(f"{', '.join(sorted(both))}: open or switched, not both")
    open_chargers(bundle, opened)
    open_chargers(bundle, switched, switched=True)
    args.out.mkdir(parents=True)
    # The roster is written anew when the seed goes in.
    for file in args.folder.iterdir():
        if file.is_file() and file.name not in ("bundle.json", bundle["overlay"], "roster.toml"):
            shutil.copy2(file, args.out / file.name)
    write(args.out / "bundle.json", json.dumps(bundle, ensure_ascii=False, indent=1) + "\n")
    write(args.out / bundle["overlay"], json.dumps(overlay, ensure_ascii=False) + "\n")
    print(f"{len(serials)} of {len(bundle['robots'])} robots speak VDA 5050: {', '.join(sorted(serials))}")


def make_rosters(args) -> None:
    certs = args.certs.resolve() if args.certs else None
    charges = tuple(float(c) for c in args.start_charges.split(",") if c)
    rates = tuple(f"{key} = {float(rate)}" for key, rate in (
        ("drain_per_metre", args.drain_per_metre), ("charge_per_second", args.charge_per_second)) if rate is not None)
    sim, vda, ids = split(args.roster.read_text(encoding="utf-8"), args.map, args.broker,
                          dealt(args.behaviours), certs, args.person_after, charges, rates)
    write(args.sim, sim)
    write(args.vda, vda)
    print(f"{len(ids)} VDA 5050 robots -> {args.vda}, the rest -> {args.sim}")
    if certs:
        missing = [i for i in ids if not (certs / f"robot-{i.replace('-', '')}.crt").exists()]
        if missing:
            print("their certificates are still to be issued:\n  cargo run -p probe-tls --bin "
                  f"probe-cert-issue -- --out {args.certs} " + " ".join(f"--robot {i}" for i in missing))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    steps = parser.add_subparsers(required=True)
    one = steps.add_parser("bundle", help="a seed's folder with part of its robots turned")
    one.add_argument("folder", type=pathlib.Path)
    one.add_argument("out", type=pathlib.Path)
    one.add_argument("--robots", type=int, required=True, help="how many to turn")
    one.add_argument("--seed", type=int, default=1, help="draws which")
    one.add_argument("--open-chargers", default="", help="the chargers that ask a robot for no signal, by tag")
    one.add_argument("--switched-chargers", default="", help="the chargers the fleet switches on and off, by tag")
    one.set_defaults(run=make_bundle)
    two = steps.add_parser("rosters", help="the two rosters of a seed that has gone in")
    two.add_argument("roster", type=pathlib.Path)
    two.add_argument("--map", required=True, help="the map's id in Solution")
    two.add_argument("--sim", type=pathlib.Path, required=True)
    two.add_argument("--vda", type=pathlib.Path, required=True)
    two.add_argument("--broker", default="127.0.0.1:1883")
    two.add_argument("--behaviours", default="none")
    two.add_argument("--person-after", type=float, help="s until somebody ends a pause at the robot; nobody without")
    two.add_argument("--start-charges", default="", help="%% of the first robots, in place of the roster's")
    two.add_argument("--drain-per-metre", type=float, help="%% a metre")
    two.add_argument("--charge-per-second", type=float, help="%% a second on a charger")
    two.add_argument("--certs", type=pathlib.Path, help="the folder of the certificates; plaintext without")
    two.set_defaults(run=make_rosters)
    args = parser.parse_args()
    try:
        args.run(args)
    except (ValueError, OSError) as e:
        print(e, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
