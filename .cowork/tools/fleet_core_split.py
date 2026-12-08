"""Move one unit of `fleet_core.rs` into `fleet_core/<unit>.rs`, unchanged (TASK-244 S1).

The unit's members come from TASK-244 §6.4 (one bullet per unit):
  name          a `FleetCore` method
  W::name       a `WorldContext` method
  free::name    a free function
  Type::*       every impl block of `Type` (the definition stays in the root)
A private type or const moves with the unit only when nothing left behind names it.
A moved fn becomes `pub(super)` when anything outside the unit names it (the root,
its tests, other files under `fleet_core/`); the rest keep their visibility.
The new file imports from `super` by name: pedantic `wildcard_imports` fires outside
test modules.

usage: python .cowork/tools/fleet_core_split.py <unit> [--doc "<module doc line>"] [--dry-run]
Before writing, checks that every moved item's text appears unchanged in the new
file (bar the added `pub(super) `).
"""
import argparse
import re
import sys
import textwrap
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CORE = ROOT / "servers/fleet/src/fleet_core.rs"
SUBDIR = ROOT / "servers/fleet/src/fleet_core"
TASK = ROOT / ".cowork/04_implementation/tasks/TASK-244.md"


def mask(text):
    """Blanks out comments and string/char literal contents, keeping newlines and offsets."""
    out, i, n = [], 0, len(text)
    while i < n:
        c, nx = text[i], text[i + 1: i + 2]
        if c == "/" and nx == "/":
            j = text.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif c == "/" and nx == "*":
            d, j = 0, i
            while j < n:
                if text.startswith("/*", j):
                    d, j = d + 1, j + 2
                elif text.startswith("*/", j):
                    d, j = d - 1, j + 2
                    if d == 0:
                        break
                else:
                    j += 1
            out.append(re.sub(r"[^\n]", " ", text[i:j]))
            i = j
        elif (m := re.match(r'b?r(#*)"', text[i:i + 10])) and not (
                i and (text[i - 1].isalnum() or text[i - 1] == "_")):
            end = '"' + m.group(1)
            j = text.find(end, i + len(m.group(0)))
            j = n if j < 0 else j + len(end)
            out.append(re.sub(r"[^\n]", " ", text[i:j]))
            i = j
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            out.append('"' + re.sub(r"[^\n]", " ", text[i + 1:j]) + '"')
            i = j + 1
        elif c == "'" and (m := re.match(r"'(\\.[^']*|[^'\\])'", text[i:i + 12])):
            out.append(" " * len(m.group(0)))
            i += len(m.group(0))
        else:
            out.append(c)
            i += 1
    return "".join(out)


FN = re.compile(r"^(\s*)(pub(\([^)]*\))?\s+)?(const\s+)?(async\s+)?fn\s+([A-Za-z_]\w*)")
IMPL = re.compile(r"^impl\b(.*)")
TYPE = re.compile(r"^(pub(\([^)]*\))?\s+)?(struct|enum|const|static|type)\s+([A-Za-z_]\w*)")


def item_start(lines, sig):
    """Returns the 0-based first line of the item at `sig`: its docs, comments and attributes."""
    k = sig - 1
    while k >= 0:
        s = lines[k].strip()
        if s.startswith(("///", "//")) or (s.startswith("#[") and s.endswith("]")):
            k -= 1
        elif s.endswith(")]") or s == "]":
            # A multi-line attribute: walk back to its `#[`.
            depth = 0
            while k >= 0:
                depth += lines[k].count("]") - lines[k].count("[")
                if lines[k].strip().startswith("#[") and depth <= 0:
                    break
                k -= 1
            k -= 1
        else:
            break
    return k + 1


def parse(text):
    """Returns the root's lines, masked lines, items, and the line `mod tests` opens on."""
    lines, m = text.split("\n"), mask(text).split("\n")
    items, depth, impl, open_item, tests_at = [], 0, None, None, len(m)
    for i, ml in enumerate(m):
        if depth == 0 and re.match(r"^(pub\(crate\) )?mod tests\b", ml):
            tests_at = i
            break
        if depth == 0:
            if (mi := IMPL.match(ml)) and "{" in ml:
                hdr = mi.group(1)[: mi.group(1).index("{")].strip()
                target = hdr.split(" for ")[-1] if " for " in hdr else re.sub(r"^<[^>]*>\s*", "", hdr)
                impl = {"kind": "impl", "target": re.sub(r"<.*", "", target).strip(),
                        "trait": " for " in hdr, "start": item_start(lines, i), "sig": i, "fns": []}
                items.append(impl)
            elif mf := FN.match(ml):
                open_item = {"kind": "fn", "owner": "free", "name": mf.group(6), "vis": mf.group(2),
                             "start": item_start(lines, i), "sig": i}
                items.append(open_item)
            elif mt := TYPE.match(ml):
                open_item = {"kind": mt.group(3), "name": mt.group(4), "vis": mt.group(1),
                             "start": item_start(lines, i), "sig": i}
                items.append(open_item)
        elif depth == 1 and impl is not None and (mf := FN.match(ml)):
            open_item = {"kind": "fn", "owner": impl["target"], "name": mf.group(6), "vis": mf.group(2),
                         "start": item_start(lines, i), "sig": i, "in_impl": True}
            impl["fns"].append(open_item)
        before = depth
        depth += ml.count("{") - ml.count("}")
        if open_item is not None:
            seg = "\n".join(m[open_item["sig"]: i + 1])
            base = 1 if open_item.get("in_impl") else 0
            balanced = seg.count("{") == seg.count("}")
            if depth == base and balanced and ("{" in seg or seg.rstrip().endswith(";")):
                open_item["end"] = i
                open_item = None
        if impl is not None and before >= 1 and depth == 0:
            impl["end"] = i
            impl = None
    return lines, m, items, tests_at


def unit_members(unit):
    """Returns the member tokens of `unit` from TASK-244 §6.4."""
    text = TASK.read_text(encoding="utf-8")
    m = re.search(r"^- \*\*" + re.escape(unit) + r"\*\* — (.*)$", text, re.M)
    if not m:
        sys.exit(f"unit {unit!r} not in TASK-244 §6.4")
    parts = m.group(1).split(" · ")
    toks = parts[0].split()
    for part in parts[1:]:
        if part.startswith("타입과 impl:"):
            toks += part.split(":", 1)[1].split()
    return toks


def word(name):
    return re.compile(r"(?<![\w])" + re.escape(name) + r"(?![\w])")


def prune():
    """Drops the imports clippy reports unused in the root and its submodules, then formats."""
    import json
    import subprocess
    for _ in range(3):
        out = subprocess.run(
            ["cargo", "clippy", "-p", "probe-fleet-server", "--all-targets", "--message-format=json",
             "--", "-D", "warnings"], cwd=ROOT, capture_output=True, text=True, encoding="utf-8").stdout
        drop = {}
        for raw in out.splitlines():
            msg = json.loads(raw).get("message") if raw.startswith("{") else None
            if not msg or (msg.get("code") or {}).get("code") != "unused_imports":
                continue
            for sp in msg["spans"]:
                path = (ROOT / sp["file_name"]).resolve()
                if path == CORE or SUBDIR in path.parents:
                    drop.setdefault(path, set()).add(sp["text"][0]["text"][sp["column_start"] - 1: sp["column_end"] - 1])
        if not drop:
            break
        for path, names in drop.items():
            src = path.read_text(encoding="utf-8")

            def strip(m):
                inner = [x.strip() for x in m.group(2).split(",") if x.strip() and x.strip() not in names]
                return f"{m.group(1)}{{{', '.join(inner)}}};" if inner else ""
            src = re.sub(r"^(use (?:super|[a-z_]+)::)\{([^}]*)\};\n?", strip, src, flags=re.M)
            path.write_text(src, encoding="utf-8", newline="\n")
            print(f"pruned {sorted(names)} in {path.name}")
        subprocess.run(["cargo", "fmt", "-p", "probe-fleet-server"], cwd=ROOT, check=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("unit")
    ap.add_argument("--doc", default="")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()
    if a.unit == "--prune" or a.unit == "prune":
        prune()
        return
    text = CORE.read_text(encoding="utf-8")
    lines, m, items, tests_at = parse(text)
    toks = unit_members(a.unit)
    fc = {t for t in toks if "::" not in t}
    wc = {t[3:] for t in toks if t.startswith("W::")}
    free = {t[6:] for t in toks if t.startswith("free::")}
    owned = {t[:-3] for t in toks if t.endswith("::*")}

    moved = {"FleetCore": [], "WorldContext": []}
    free_fns, impls, found = [], [], set()
    for it in items:
        if it["kind"] == "impl":
            if it["target"] in owned:
                impls.append(it)
                found.add(it["target"] + "::*")
            elif it["target"] in moved and not it["trait"]:
                want, tag = (fc, "") if it["target"] == "FleetCore" else (wc, "W::")
                for f in it["fns"]:
                    if f["name"] in want:
                        moved[it["target"]].append(f)
                        found.add(tag + f["name"])
        elif it["kind"] == "fn" and it["name"] in free:
            free_fns.append(it)
            found.add("free::" + it["name"])
    missing = [t for t in toks if t not in found]
    if missing:
        sys.exit(f"not found in fleet_core.rs: {missing}")
    fns = moved["FleetCore"] + moved["WorldContext"] + free_fns

    gone = set()
    for it in fns + impls:
        gone.update(range(it["start"], it["end"] + 1))
    others = "\n".join(mask(p.read_text(encoding="utf-8")) for p in sorted(SUBDIR.rglob("*.rs")))
    used_here = set(re.findall(r"\b[A-Za-z_]\w*\b", "\n".join(m[i] for i in sorted(gone))))
    types = []
    for it in items:
        if it["kind"] in ("struct", "enum", "const", "static", "type") and not it["vis"] and it["name"] in used_here:
            span = range(it["start"], it["end"] + 1)
            rest = "\n".join(m[i] for i in range(len(m)) if i not in gone and i not in span)
            if not word(it["name"]).search(rest + "\n" + others):
                types.append(it)
    for it in types:
        gone.update(range(it["start"], it["end"] + 1))
    outside = "\n".join(m[i] for i in range(len(m)) if i not in gone) + "\n" + others

    def body(it):
        return "\n".join(lines[it["start"]: it["end"] + 1])

    widened = []

    def widen(it):
        txt = body(it)
        if it["vis"]:
            return txt
        if it["owner"] == "free":
            pat = word(it["name"])
        else:
            pat = re.compile(r"(\.|::)\s*" + re.escape(it["name"]) + r"\s*(::<[^>]*>)?\s*\(")
        if not pat.search(outside):
            return txt
        widened.append(it["name"])
        ls = txt.split("\n")
        at = it["sig"] - it["start"]
        ls[at] = re.sub(r"^(\s*)((const\s+)?(async\s+)?fn\s)", r"\1pub(super) \2", ls[at], count=1)
        return "\n".join(ls)

    def widen_type(it):
        txt = body(it)
        if not word(it["name"]).search(outside):
            return txt
        widened.append(it["name"])
        ls = txt.split("\n")
        at = it["sig"] - it["start"]
        ls[at] = re.sub(r"^(struct|enum|const|static|type)\b", r"pub(super) \1", ls[at], count=1)
        return "\n".join(ls)

    parts = [widen_type(t) for t in sorted(types, key=lambda x: x["start"])]
    for owner, fs in moved.items():
        if fs:
            fs = sorted(fs, key=lambda x: x["start"])
            parts.append(f"impl {owner} {{\n" + "\n\n".join(widen(f) for f in fs) + "\n}")
    parts += [widen(f) for f in sorted(free_fns, key=lambda x: x["start"])]
    parts += [body(i) for i in sorted(impls, key=lambda x: x["start"])]
    new_body = "\n\n".join(parts) + "\n"

    # What the new file may import from the root: the root's items and its `use` leaves.
    head = mask("\n".join(lines[:tests_at]))
    uses = "\n".join(re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?use\s[^;]*;", head, re.M))
    root_names = {"FleetCore", "WorldContext"}
    root_names |= set(re.findall(r"([A-Za-z_]\w*)\s*(?=[,};])", uses)) - {"self", "super", "crate"}
    root_names |= set(re.findall(r"\bas\s+([A-Za-z_]\w*)", uses))
    root_names |= set(re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*;", head, re.M))
    for it in items:
        if it["kind"] != "impl" and it not in types and it not in free_fns:
            root_names.add(it["name"])
    new_m = mask(new_body)
    wanted = sorted(n for n in root_names if re.search(r"(?<![.\w])" + re.escape(n) + r"\b", new_m))
    doc = textwrap.fill(a.doc, width=84, initial_indent="//! ", subsequent_indent="//! ")
    header = (doc + "\n\n" if a.doc else "") + "use super::{" + ", ".join(wanted) + "};\n\n"
    new_file = header + new_body

    # Self-check: every moved item's text is in the new file, bar the widening.
    plain = re.sub(r"pub\(super\) ((const |async )?fn |struct |enum |const |static |type )", r"\1", new_file)
    pre = sum(body(it).count("pub(super) ") for it in fns + impls + types)
    if pre:
        sys.exit("a moved item already carries pub(super); widen by hand")
    for it in fns + impls + types:
        if body(it) not in plain:
            sys.exit(f"self-check failed for the item at line {it['start'] + 1}")

    kept, blank = [], 0
    for i, ln in enumerate(lines):
        if i in gone:
            continue
        blank = blank + 1 if ln.strip() == "" else 0
        if blank <= 1:
            kept.append(ln)
    root_new = "\n".join(kept)
    # The root, its tests and the other submodules still name some moved free fns
    # and types bare: the root imports them back from the unit.
    root_m = mask(root_new)
    back = sorted(it["name"] for it in free_fns + types
                  if word(it["name"]).search(root_m) or word(it["name"]).search(others))
    decl = f"mod {a.unit};\n" + (f"use {a.unit}::{{{', '.join(back)}}};\n" if back else "")
    if f"mod {a.unit};" not in root_new:
        at = re.search(r"^mod congestion;\n", root_new, re.M).start()
        root_new = root_new[:at] + decl + root_new[at:]
    print(f"{a.unit}: fns {len(fns)} · impl blocks {len(impls)} · types/consts {len(types)} · "
          f"lines out {len(gone)} · pub(super) {len(widened)} · imports {len(wanted)}")
    if a.dry_run:
        return
    (SUBDIR / f"{a.unit}.rs").write_text(new_file, encoding="utf-8", newline="\n")
    CORE.write_text(root_new, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
