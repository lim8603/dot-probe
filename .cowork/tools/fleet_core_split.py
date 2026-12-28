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


def mask(text, strings=None):
    """Blanks out comments and string/char literal contents, keeping newlines and offsets.

    When `strings` is a list, each string literal's (start, end) offsets are added to it.
    """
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
            if strings is not None:
                strings.append((i, j))
            i = j
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            out.append('"' + re.sub(r"[^\n]", " ", text[i + 1:j]) + '"')
            if strings is not None:
                strings.append((i, j + 1))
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
        if s.startswith("#[") and " // " in s:
            # An attribute with a trailing comment: `#[allow(…)] // why`.
            s = s[: s.index(" // ")].rstrip()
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
    """Drops the imports clippy reports unused in the root and its submodules, then formats.

    Each report names a line: only the `use` statement on that line loses the name,
    so a test's own local `use` of the same name is left alone. An import the library
    build leaves unused but the test build uses moves to its own `#[cfg(test)]` line.
    """
    import json
    import subprocess

    def unused(targets):
        out = subprocess.run(
            ["cargo", "clippy", "-p", "probe-fleet-server", *targets, "--message-format=json",
             "--", "-D", "warnings"], cwd=ROOT, capture_output=True, text=True, encoding="utf-8").stdout
        found = {}
        for raw in out.splitlines():
            msg = json.loads(raw).get("message") if raw.startswith("{") else None
            if msg and msg.get("level") == "error" and (msg.get("code") or {}).get("code") not in (None, "unused_imports"):
                # A build that fails for another reason reports imports unused that are not.
                sys.exit(f"prune: the build has other errors ({msg['code']['code']}); fix those first")
            if not msg or (msg.get("code") or {}).get("code") != "unused_imports":
                continue
            for sp in msg["spans"]:
                path = (ROOT / sp["file_name"]).resolve()
                if path == CORE or SUBDIR in path.parents:
                    # A whole `use a::b::Name;` is reported by its path: keep the last segment.
                    name = sp["text"][0]["text"][sp["column_start"] - 1: sp["column_end"] - 1].split("::")[-1]
                    found.setdefault(path, set()).add((sp["line_start"], name))
        return found

    for _ in range(3):
        # `--tests` also builds the library without cfg(test), for the integration tests.
        lib, tests = unused(["--lib"]), unused(["--lib", "--profile", "test"])
        paths = set(lib) | set(tests)
        if not paths:
            break
        for path in paths:
            # The test build compiles every line the library build does, and the tests too.
            drop = tests.get(path, set())
            test_only = lib.get(path, set()) - drop
            src = path.read_text(encoding="utf-8")

            def span(m):
                first = src.count("\n", 0, m.start()) + 1
                return first, first + m.group(0).count("\n")

            def named(pairs, m):
                lo, hi = span(m)
                return {n for ln, n in pairs if lo <= ln <= hi}

            def strip(m):
                ind, head = m.group(1), m.group(2)
                gone, later = named(drop, m), named(test_only, m)
                names = [x.strip() for x in m.group(3).split(",") if x.strip()]
                keep = [x for x in names if x not in gone and x not in later]
                moved = [x for x in names if x in later]
                out = f"{ind}{head}{{{', '.join(keep)}}};\n" if keep else ""
                if moved:
                    out += f"{ind}#[cfg(test)]\n{ind}{head}{{{', '.join(moved)}}};\n"
                return out

            def strip_one(m):
                name = m.group(4) or m.group(3)
                if name in named(drop, m):
                    return ""
                if name in named(test_only, m):
                    return f"{m.group(1)}#[cfg(test)]\n{m.group(0)}"
                return m.group(0)

            def strip_glob(m):
                # A unit's tests that name nothing of the unit itself.
                return "" if {"*", "super"} & named(drop, m) else m.group(0)
            # Every edit is worked out on the text as read, then applied from the end,
            # so the line a report gives still points at its statement.
            edits = []
            for pat, fn in ((r"^([ \t]*)(use [\w:]+::)\{([^{}]*)\};\n", strip),
                            (r"^([ \t]*)use ([\w:]+::)(\w+)(?: as (\w+))?;\n", strip_one),
                            (r"^[ \t]*use super::\*;\n", strip_glob)):
                for m in re.finditer(pat, src, flags=re.M):
                    rep = fn(m)
                    if rep != m.group(0):
                        edits.append((m.start(), m.end(), rep))
            for a, b, rep in sorted(edits, reverse=True):
                src = src[:a] + rep + src[b:]
            path.write_text(src, encoding="utf-8", newline="\n")
            print(f"pruned {sorted(n for _, n in drop)} test-only {sorted(n for _, n in test_only)} in {path.name}")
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
    # A type in the signature of a fn the unit opens to the root stays in the root:
    # moved, it would leak as a private type, and its fields would have to widen too.
    def opened(f, outside_m):
        if f["vis"]:
            return True
        n = re.escape(f["name"])
        if f["owner"] == "free":
            return bool(word(f["name"]).search(outside_m))
        return bool(re.search(r"\.\s*" + n + r"\s*(::<[^>]*>)?\s*\(|::" + n + r"\b", outside_m))

    def signature(f):
        sig = []
        for i in range(f["sig"], f["end"] + 1):
            sig.append(m[i])
            if "{" in m[i]:
                break
        return "\n".join(sig)

    while True:
        span_of = set(gone)
        for t in types:
            span_of.update(range(t["start"], t["end"] + 1))
        outside_m = "\n".join(m[i] for i in range(len(m)) if i not in span_of) + "\n" + others
        sigs = "\n".join(signature(f) for f in fns + [g for i in impls for g in i["fns"]] if opened(f, outside_m))
        keep = [t for t in types if not word(t["name"]).search(sigs)]
        if len(keep) == len(types):
            break
        types = keep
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
            # A call, or a path handed on uncalled (`.map(Type::name)`).
            n = re.escape(it["name"])
            pat = re.compile(r"\.\s*" + n + r"\s*(::<[^>]*>)?\s*\(|::" + n + r"\b")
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
    def widen_impl(it):
        # Each method keeps its own lines; only those named outside are widened.
        # A trait impl's methods take the trait's visibility and cannot carry one.
        if it["trait"]:
            return body(it)
        txt = body(it).split("\n")
        for f in reversed(it["fns"]):
            s, e = f["start"] - it["start"], f["end"] - it["start"]
            txt[s: e + 1] = widen(f).split("\n")
        return "\n".join(txt)

    parts += [widen_impl(i) for i in sorted(impls, key=lambda x: x["start"])]
    new_body = "\n\n".join(parts) + "\n"

    # What the new file may import from the root: the root's items and its `use` leaves.
    head = mask("\n".join(lines[:tests_at]))
    uses = "\n".join(re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?use\s[^;]*;", head, re.M))
    root_names = {"FleetCore", "WorldContext"}
    root_names |= set(re.findall(r"([A-Za-z_]\w*)\s*(?=[,};])", uses)) - {"self", "super", "crate"}
    root_names |= set(re.findall(r"\bas\s+([A-Za-z_]\w*)", uses))
    root_names |= set(re.findall(r"([A-Za-z_]\w*)::\{[^}]*\bself\b", uses))
    root_names |= set(re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*[;{]", head, re.M))
    for it in items:
        if it["kind"] != "impl" and it not in types and it not in free_fns:
            root_names.add(it["name"])
    new_m = mask(new_body)
    wanted = sorted(n for n in root_names if re.search(r"(?<![\w])(?:(?<=\.\.)|(?<!\.))" + re.escape(n) + r"\b", new_m))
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
    # Names only the root's tests use go to the tests' own imports: rustc counts an
    # import reached only through the tests' `use super::*` as unused.
    root_m = mask(root_new)
    split = re.search(r"^(pub\(crate\) )?mod tests \{\n", root_m, re.M)
    lib_m, test_m = (root_m[: split.start()], root_m[split.start():]) if split else (root_m, "")
    moving = [it["name"] for it in free_fns + types]
    back = sorted(n for n in moving if word(n).search(lib_m) or word(n).search(others))
    test_back = sorted(n for n in moving if n not in back and word(n).search(test_m))
    if test_back:
        glob = re.search(r"^(pub\(crate\) )?mod tests \{\n", root_new, re.M)
        root_new = (root_new[: glob.end()] + f"    use super::{a.unit}::{{{', '.join(test_back)}}};\n"
                    + root_new[glob.end():])
    # A free fn that was `pub` or `pub(crate)` keeps its path through a re-export.
    vis_of = {f["name"]: (f["vis"] or "").strip() for f in free_fns}
    exported = {}
    for f in free_fns:
        if vis_of[f["name"]]:
            exported.setdefault(vis_of[f["name"]], []).append(f["name"])
    back = [n for n in back if not vis_of.get(n)]
    test_back = [n for n in test_back if not vis_of.get(n)]
    decl = f"mod {a.unit};\n" + (f"use {a.unit}::{{{', '.join(back)}}};\n" if back else "")
    for vis, names in sorted(exported.items()):
        decl += f"{vis} use {a.unit}::{{{', '.join(sorted(names))}}};\n"
    if f"mod {a.unit};" not in root_new:
        at = re.search(r"^mod congestion;\n", root_new, re.M).start()
        root_new = root_new[:at] + decl + root_new[at:]
    print(f"{a.unit}: fns {len(fns)} · impl blocks {len(impls)} · types/consts {len(types)} · "
          f"lines out {len(gone)} · pub(super) {len(widened)} · imports {len(wanted)}")
    if a.dry_run:
        return
    (SUBDIR / f"{a.unit}.rs").write_text(new_file, encoding="utf-8", newline="\n")
    CORE.write_text(root_new, encoding="utf-8", newline="\n")


UNITS = ["world", "doors", "node_holds", "traffic", "shadow", "give_way", "stalls", "parking", "rejoin",
         "allocation", "dispatch", "interrupts", "intake", "sw_update", "order_end", "holds", "progress",
         "views", "charging", "charge_watch", "alarms", "lifecycle", "setup", "tick"]
TEST_KEYWORDS = [
    ("charg", "charging"), ("soc", "charge_watch"), ("drain", "charge_watch"), ("trip", "charge_watch"),
    ("shadow", "shadow"), ("head_on", "shadow"), ("give_way", "give_way"), ("gives_way", "give_way"),
    ("in_the_way", "give_way"), ("field", "give_way"), ("park", "parking"), ("wait_node", "parking"),
    ("rejoin", "rejoin"), ("off_graph", "rejoin"), ("stranded", "rejoin"), ("door", "doors"),
    ("ring", "stalls"), ("stall", "stalls"), ("software", "sw_update"), ("sw_update", "sw_update"),
    ("hold", "holds"), ("held", "holds"), ("quarantin", "holds"), ("redirect", "holds"),
    ("ledger", "order_end"), ("retire", "order_end"), ("admi", "intake"), ("intake", "intake"),
    ("reject", "intake"), ("expire", "intake"), ("overdue", "intake"), ("template", "intake"),
    ("cancel", "interrupts"), ("reroute", "interrupts"), ("take_back", "interrupts"),
    ("withdraw", "interrupts"), ("own_move", "interrupts"), ("course", "interrupts"),
    ("swap", "lifecycle"), ("reserve", "lifecycle"), ("handover", "lifecycle"), ("restore", "lifecycle"),
    ("restart", "lifecycle"), ("alarm", "alarms"), ("readiness", "alarms"), ("comms", "alarms"),
    ("clock", "alarms"), ("estop", "alarms"), ("breaker", "alarms"), ("estimat", "allocation"),
    ("allocat", "allocation"), ("pinned", "allocation"), ("call_back", "allocation"),
    ("dispatch", "dispatch"), ("unroutable", "dispatch"), ("refus", "dispatch"), ("release", "traffic"),
    ("traffic", "traffic"), ("turn", "traffic"), ("zone", "traffic"), ("lane", "node_holds"),
    ("progress", "progress"), ("payload", "views"), ("closed", "world"), ("pause", "tick"),
]
ITEM = re.compile(r"^\s*(pub(\([^)]*\))?\s+)?(struct|enum|const|static|type|trait|mod)\s+([A-Za-z_]\w*)")


def string_lines(text):
    """Returns the 0-based lines that begin inside a string literal: dedenting them would change it."""
    # The literals' own offsets, plain and raw alike: a raw string is masked whole,
    # quotes included, so its quotes cannot be read back off the mask.
    spans = []
    mask(text, spans)
    inside = set()
    for start, end in spans:
        first = text.count("\n", 0, start)
        for k in range(first + 1, first + 1 + text.count("\n", start, end)):
            inside.add(k)
    return inside


def self_test():
    """Checks the string guard on plain, escaped and raw literals spanning lines."""
    sample = 'let a = "one\n    two";\nlet b = r#"x\n    "y"\n    z"#;\nlet c = "\\"q\\"";\n    tail();\n'
    got = string_lines(sample)
    assert got == {1, 3, 4}, got
    print("self-test ok")


def tests_block(lines, m):
    """Returns (open line, close line, items) of the root's `mod tests { … }`."""
    start = next(i for i, l in enumerate(m) if re.match(r"^(pub\(crate\) )?mod tests \{", l))
    items, depth, cur, attr = [], 0, None, 0
    for i in range(start, len(m)):
        ml = m[i]
        s = ml.strip()
        if i > start and depth == 1 and cur is None and s:
            if attr or s.startswith("#["):
                attr += ml.count("[") - ml.count("]")
            elif s != "}":
                if mf := FN.match(ml):
                    cur = {"kind": "fn", "name": mf.group(6), "vis": mf.group(2)}
                elif s.startswith("use "):
                    cur = {"kind": "use", "name": None, "vis": None}
                elif s.startswith("impl"):
                    tgt = re.sub(r"^impl(<[^>]*>)?\s+", "", s).split("{")[0]
                    cur = {"kind": "impl", "name": tgt.split(" for ")[-1].strip(), "vis": None}
                elif mi := ITEM.match(ml):
                    cur = {"kind": mi.group(3), "name": mi.group(4), "vis": mi.group(1)}
                elif re.match(r"^[a-z_]+!\s*[{(\[]", s):
                    cur = {"kind": "macro", "name": None, "vis": None}
                else:
                    sys.exit(f"tests_block: unknown item at line {i + 1}: {s[:60]}")
                cur.update(start=item_start(lines, i), sig=i)
        depth += ml.count("{") - ml.count("}")
        if cur is not None and depth == 1:
            seg = "\n".join(m[cur["sig"]: i + 1])
            if seg.count("{") == seg.count("}") and (s.endswith("}") or s.endswith(";")):
                cur["end"] = i
                attrs = "\n".join(lines[cur["start"]: cur["sig"]])
                cur["test"] = cur["kind"] == "fn" and ("#[test]" in attrs or "#[tokio::test" in attrs)
                if cur["kind"] == "macro":
                    # `thread_local! { static NAME … }`: the static is what others name.
                    found = re.search(r"\bstatic\s+([A-Za-z_]\w*)", "\n".join(m[cur["sig"]: i + 1]))
                    cur["name"] = found.group(1) if found else None
                items.append(cur)
                cur = None
        if i > start and depth == 0:
            return start, i, items
    sys.exit("tests_block: no end")


def unit_defs():
    """Maps each name a unit file defines (fns and types) to that unit; shared names drop out."""
    seen = {}
    for u in UNITS:
        p = SUBDIR / f"{u}.rs"
        if not p.exists():
            continue
        for n in set(re.findall(r"\b(?:fn|struct|enum|const)\s+([A-Za-z_]\w*)", mask(p.read_text(encoding="utf-8")))):
            seen.setdefault(n, set()).add(u)
    return {n: next(iter(us)) for n, us in seen.items() if len(us) == 1}


def test_overrides():
    return dict(re.findall(r"`(\w+)` → (\w+)", TASK.read_text(encoding="utf-8")))


def assign_tests(lines, m, items):
    """Returns {test name: (unit, margin, top three)} by what each test calls, as in TASK-244 §6.2 rule 7."""
    import math
    defs = unit_defs()
    for gen in ("new", "of", "default", "tick", "fmt", "take", "build", "id"):
        defs.pop(gen, None)
    for k in [k for k, u in defs.items() if u in ("tick", "setup")]:
        defs.pop(k)
    helpers = {it["name"]: it for it in items if it["kind"] == "fn" and not it["test"]}
    tests = [it for it in items if it.get("test")]

    def names(it):
        return set(re.findall(r"(?<![\w])([A-Za-z_]\w*)", "\n".join(m[it["sig"]: it["end"] + 1])))
    df = {}
    for t in tests:
        for n in names(t) & set(defs):
            df[n] = df.get(n, 0) + 1

    # What a tenth of the tests or more call is how tests are built, not what they test.
    for n in [n for n, c in df.items() if c * 10 > len(tests)]:
        defs.pop(n)

    def score_of(it):
        sc = {}
        for n in names(it) & set(defs):
            sc[defs[n]] = sc.get(defs[n], 0) + math.log(len(tests) / (1 + df.get(n, 0)))
        return sc
    hs = {h: score_of(it) for h, it in helpers.items()}
    over = test_overrides()
    out = {}
    for t in tests:
        sc = score_of(t)
        for h in names(t) & set(helpers):
            if h != t["name"]:
                for u, v in hs[h].items():
                    sc[u] = sc.get(u, 0) + 0.5 * v
        for kw, u in TEST_KEYWORDS:
            if kw in t["name"]:
                sc[u] = sc.get(u, 0) + 3
        top = sorted(sc.items(), key=lambda x: -x[1])[:3]
        unit = top[0][0] if top else None
        margin = top[0][1] - (top[1][1] if len(top) > 1 else 0) if top else 0
        out[t["name"]] = [unit, round(margin, 2), [(u, round(v, 1)) for u, v in top]]
    names_in_order = [t["name"] for t in tests]
    for i, n in enumerate(names_in_order):
        if out[n][0] is None or out[n][1] < 1:
            near = {}
            for j in range(max(0, i - 3), min(len(names_in_order), i + 4)):
                o = out[names_in_order[j]]
                if j != i and o[0] and o[1] >= 1:
                    near[o[0]] = near.get(o[0], 0) + 1
            if near:
                out[n][0] = max(near.items(), key=lambda x: x[1])[0]
    for n, u in over.items():
        if n in out:
            out[n][0] = u
    return out


def root_lib_names(lines, m, upto):
    """Names a submodule can import from the root: its items, `use` leaves and modules."""
    head = mask("\n".join(lines[:upto]))
    uses = "\n".join(re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?use\s[^;]*;", head, re.M))
    names = set(re.findall(r"([A-Za-z_]\w*)\s*(?=[,};])", uses)) - {"self", "super", "crate"}
    names |= set(re.findall(r"\bas\s+([A-Za-z_]\w*)", uses))
    names |= set(re.findall(r"([A-Za-z_]\w*)::\{[^}]*\bself\b", uses))
    names |= set(re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*[;{]", head, re.M))
    names |= set(re.findall(r"^(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|const|static|type|trait|fn)\s+([A-Za-z_]\w*)", head, re.M))
    return names | {"FleetCore", "WorldContext"}


def move_tests(unit, dry):
    """Moves `unit`'s tests, and the helpers only they use, to `fleet_core/<unit>/tests.rs`."""
    text = CORE.read_text(encoding="utf-8")
    lines, m = text.split("\n"), mask(text).split("\n")
    open_at, close_at, items = tests_block(lines, m)
    asg = assign_tests(lines, m, items)
    mine = [it for it in items if it.get("test") and asg[it["name"]][0] == unit]
    if not mine:
        print(f"{unit}: no tests")
        return
    movable = [it for it in items if it["kind"] not in ("use",) and not it.get("test")]
    ext = "\n".join(mask(p.read_text(encoding="utf-8")) for p in sorted(SUBDIR.rglob("*.rs")))
    ext += "\n" + "\n".join(mask(p.read_text(encoding="utf-8")) for p in (ROOT / "servers/fleet/src").glob("*.rs") if p != CORE)

    def body_m(it):
        return "\n".join(m[it["start"]: it["end"] + 1])
    going = {id(it) for it in mine}
    while True:
        added = False
        for h in movable:
            if id(h) in going or not h["name"]:
                continue
            pat = word(h["name"])
            users = [it for it in items if it is not h and it["kind"] != "use" and pat.search(body_m(it))]
            if users and all(id(u) in going for u in users) and not pat.search(ext):
                # An impl moves with its type, a type with its impls.
                kin = [x for x in movable if x["name"] == h["name"] and x is not h]
                going.add(id(h))
                going.update(id(x) for x in kin)
                added = True
        if not added:
            break
    moving = [it for it in items if id(it) in going]
    gone = set()
    for it in moving:
        gone.update(range(it["start"], it["end"] + 1))
    in_str = string_lines(text)

    def dedent(it):
        out = []
        for i in range(it["start"], it["end"] + 1):
            ln = lines[i]
            out.append(ln[4:] if i not in in_str and ln.startswith("    ") else ln.lstrip(" ") if i not in in_str and not ln.strip() else ln)
        return "\n".join(out)
    moved_text = "\n\n".join(dedent(it) for it in moving) + "\n"
    moved_m = mask(moved_text)
    staying = [it for it in items if id(it) not in going and it["kind"] != "use" and it["name"]]
    shared = sorted({it["name"] for it in staying if re.search(r"(?<![\w])(?:(?<=\.\.)|(?<!\.))" + re.escape(it["name"]) + r"\b", moved_m)})
    lib = root_lib_names(lines, m, open_at)
    unit_rs = SUBDIR / f"{unit}.rs"
    unit_own = set(re.findall(r"\b(?:fn|struct|enum|const|static|type)\s+([A-Za-z_]\w*)", mask(unit_rs.read_text(encoding="utf-8"))))
    from_root = sorted(n for n in lib - unit_own - set(shared)
                       if re.search(r"(?<![\w])(?:(?<=\.\.)|(?<!\.))" + re.escape(n) + r"\b", moved_m))
    header = []
    for it in items:
        if it["kind"] == "use":
            u = dedent(it)
            if u.strip() == "use super::*;":
                continue
            header.append(re.sub(r"^use super::", "use super::super::", u))
    header.append("use super::*;")
    # A name the copied header lines already bring in is not imported again.
    taken = set()
    for h in header:
        taken |= set(re.findall(r"([A-Za-z_]\w*)\s*(?=[,};])", h)) | set(re.findall(r"\bas\s+(\w+)", h))
    from_root = [n for n in from_root if n not in taken]
    if from_root:
        header.append("use super::super::{" + ", ".join(from_root) + "};")
    if shared:
        header.append("use super::super::tests::{" + ", ".join(shared) + "};")
    new_file = "\n".join(header) + "\n\n" + moved_text

    for it in moving:
        if dedent(it) not in new_file:
            sys.exit(f"self-check failed for the test item at line {it['start'] + 1}")
    # Helpers that stay in the root and the moved tests name become visible to them.
    widened = 0
    out_lines = list(lines)
    for it in staying:
        if it["name"] in shared and not it["vis"] and it["kind"] in ("fn", "struct", "enum", "const", "static", "type"):
            out_lines[it["sig"]] = re.sub(r"^(\s*)((const\s+|async\s+)*(fn|struct|enum|const|static|type)\s)",
                                          r"\1pub(super) \2", out_lines[it["sig"]], count=1)
            # A tuple struct the moved tests build needs its fields open too.
            tup = re.match(r"^(\s*pub\(super\) struct \w+(?:<[^>]*>)?)\((.*)\);\s*$", out_lines[it["sig"]])
            if tup:
                fields = [f.strip() for f in tup.group(2).split(",") if f.strip()]
                fields = [f if f.startswith("pub") else "pub(super) " + f for f in fields]
                out_lines[it["sig"]] = f"{tup.group(1)}({', '.join(fields)});"
            widened += 1
    kept, blank = [], 0
    for i, ln in enumerate(out_lines):
        if i in gone:
            continue
        blank = blank + 1 if ln.strip() == "" else 0
        if blank <= 1:
            kept.append(ln)
    print(f"{unit}: tests {len(mine)} · helpers {len(moving) - len(mine)} · lines {len(gone)} · "
          f"shared {len(shared)} · widened {widened} · root imports {len(from_root)}")
    if dry:
        return
    (SUBDIR / unit).mkdir(exist_ok=True)
    dest = SUBDIR / unit / "tests.rs"
    if dest.exists():
        # The unit already has tests: these join them, and its imports take only
        # the names it does not bring in yet.
        old = dest.read_text(encoding="utf-8")
        have = set(re.findall(r"([A-Za-z_]\w*)\s*(?=[,};])", "\n".join(
            re.findall(r"^use\s[^;]*;", old, re.M))))
        add = []
        for h in header:
            if h.strip() == "use super::*;":
                if "use super::*;" not in old:
                    add.append(h)
                continue
            mb = re.match(r"^(use [\w:]+::)\{([^}]*)\};$", h.strip(), re.S)
            if mb:
                names = [x.strip() for x in mb.group(2).split(",") if x.strip() and x.strip() not in have]
                if names:
                    add.append(f"{mb.group(1)}{{{', '.join(names)}}};")
            elif (ms := re.match(r"^use [\w:]+::(\w+);$", h.strip())) and ms.group(1) not in have:
                add.append(h)
        new_file = "\n".join(add) + ("\n" if add else "") + old.rstrip("\n") + "\n\n" + moved_text
    dest.write_text(new_file, encoding="utf-8", newline="\n")
    CORE.write_text("\n".join(kept), encoding="utf-8", newline="\n")
    src = unit_rs.read_text(encoding="utf-8")
    if "mod tests;" not in src:
        unit_rs.write_text(src.rstrip("\n") + "\n\n#[cfg(test)]\nmod tests;\n", encoding="utf-8", newline="\n")


def tighten(base):
    """Narrows back to private each `pub(super)` the split added that only the unit and its tests use.

    `base` is the commit before the split: what was `pub(super)` there stays.
    """
    import subprocess
    orig = subprocess.run(["git", "show", f"{base}:servers/fleet/src/fleet_core.rs"], cwd=ROOT,
                          capture_output=True, text=True, encoding="utf-8", check=True).stdout
    keep = set(re.findall(r"pub\(super\)\s+(?:const\s+|async\s+)*(?:fn|struct|enum|const|static|type)\s+(\w+)", orig))
    crate = {p: mask(p.read_text(encoding="utf-8")) for p in (ROOT / "servers/fleet/src").rglob("*.rs")}
    total = 0
    for u in UNITS:
        p = SUBDIR / f"{u}.rs"
        if not p.exists():
            continue
        own = {p, SUBDIR / u / "tests.rs"}
        outside = "\n".join(t for q, t in crate.items() if q not in own)
        src = p.read_text(encoding="utf-8")
        narrowed = []

        def fix(mt):
            name, kind = mt.group(4), mt.group(3)
            if name in keep:
                return mt.group(0)
            n = re.escape(name)
            if kind == "fn":
                pat = re.compile(r"\.\s*" + n + r"\s*(::<[^>]*>)?\s*\(|::" + n + r"\b|(?<![\w.])" + n + r"\s*\(")
            else:
                pat = word(name)
            if pat.search(outside):
                return mt.group(0)
            narrowed.append(name)
            return mt.group(1) + mt.group(2)
        src = re.sub(r"^(\s*)pub\(super\) ((?:const |async )*(fn|struct|enum|const|static|type)\s+(\w+))",
                     fix, src, flags=re.M)
        if narrowed:
            p.write_text(src, encoding="utf-8", newline="\n")
            total += len(narrowed)
            print(f"{u}: narrowed {len(narrowed)}")
    print(f"narrowed {total}")


def tests_file():
    """Moves what is left of the root's `mod tests { … }` (the shared helpers) to `fleet_core/tests.rs`."""
    text = CORE.read_text(encoding="utf-8")
    lines, m = text.split("\n"), mask(text).split("\n")
    open_at, close_at, _ = tests_block(lines, m)
    in_str = string_lines(text)
    body = []
    for i in range(open_at + 1, close_at):
        ln = lines[i]
        if i in in_str:
            body.append(ln)
        else:
            body.append(ln[4:] if ln.startswith("    ") else ln.strip() if not ln.strip() else ln)
    head = lines[open_at].split("{")[0].rstrip() + ";"
    new_root = lines[:open_at] + [head] + lines[close_at + 1:]
    (SUBDIR / "tests.rs").write_text("\n".join(body).strip("\n") + "\n", encoding="utf-8", newline="\n")
    CORE.write_text("\n".join(new_root), encoding="utf-8", newline="\n")
    print(f"tests.rs: {close_at - open_at - 1} lines")


def report_tests():
    text = CORE.read_text(encoding="utf-8")
    lines, m = text.split("\n"), mask(text).split("\n")
    _, _, items = tests_block(lines, m)
    asg = assign_tests(lines, m, items)
    for n, (u, margin, top) in asg.items():
        print(f"{u}\t{margin}\t{n}\t{top}")


if __name__ == "__main__":
    if len(sys.argv) >= 2 and sys.argv[1] == "tests":
        move_tests(sys.argv[2], "--dry-run" in sys.argv)
    elif len(sys.argv) >= 2 and sys.argv[1] == "test-report":
        report_tests()
    elif len(sys.argv) >= 3 and sys.argv[1] == "tighten":
        tighten(sys.argv[2])
    elif len(sys.argv) >= 2 and sys.argv[1] == "tests-file":
        tests_file()
    elif len(sys.argv) >= 2 and sys.argv[1] == "self-test":
        self_test()
    else:
        main()
