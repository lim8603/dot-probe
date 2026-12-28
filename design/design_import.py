"""Bring Claude Design canvas files into design/ byte-exact.

  unwrap <saved-mcp-result.txt>... <dest> [--size N]
      A `mcp__claude_design__read_file` result that was too large for the context is saved
      to disk by the harness. Drop the wrapper and undo the three-character escaping.
      A file past the 256 KiB read cap comes as several `offset`/`limit` reads: pass them
      in order and they are joined, provided their line ranges run on from line 1 to the
      file's last line without a gap.

  strip <file>... [--size N]
      A file fetched from a short-lived /serve/ URL carries three injected lines right after
      <head> (`data-omelette-injected`). Remove them in place.

--size is the byte size the canvas listing (`list_files`) reports; a mismatch aborts the write.
"""
import re
import sys
from pathlib import Path


def expect(size: int | None, data: bytes, name: str) -> None:
    if size is not None and len(data) != size:
        sys.exit(f"{name}: {len(data)} bytes, canvas says {size} - nothing written")


def unwrap(sources: list[Path], dest: Path, size: int | None) -> None:
    bodies = []
    # The next line a partial read must start at, and the file's line count.
    next_line, total = 1, None
    for src in sources:
        text = src.read_bytes().decode("utf-8")
        head = re.search(r"<untrusted-project-content [^>]*>\n", text)
        tail = text.rfind("\n</untrusted-project-content>")
        if not head or tail < 0:
            sys.exit(f"{src}: wrapper not found")
        if "truncated" in head.group(0):
            sys.exit(f"{src}: a line cut short - {head.group(0).strip()}")
        body = text[head.end():tail]
        window = re.search(r'lines="(\d+)-(\d+)" total_lines="(\d+)"', head.group(0))
        # A read the 256 KiB cap cut short ends with a notice line, not file content.
        cut = re.search(r"\n…\[\+\d+ bytes truncated at read_file's 256 KiB cap .*offset=(\d+)\]$", body)
        if cut:
            if not window or int(cut.group(1)) != int(window.group(2)) + 1:
                sys.exit(f"{src}: the cap notice does not match the line range")
            body = body[:cut.start()]
        if window:
            first, last, lines = (int(g) for g in window.groups())
            if first != next_line or total not in (None, lines):
                sys.exit(f"{src}: lines {first}-{last} do not follow on from line {next_line}")
            next_line, total = last + 1, lines
        elif len(sources) > 1:
            sys.exit(f"{src}: a whole read cannot be joined to others")
        bodies.append(body)
    if total is not None and next_line != total + 1:
        sys.exit(f"reads end at line {next_line - 1} of {total} - partial read")
    # Each window ends with its last line's newline, so the bodies join as they are.
    body = "".join(bodies)
    if re.search(r"&(?!lt;|gt;|amp;)", body):
        sys.exit(f"{dest.name}: raw '&' in an escaped body")
    # `&amp;` last - the original may itself contain `&lt;` spelled as `&amp;lt;`
    data = body.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").encode("utf-8")
    expect(size, data, dest.name)
    dest.write_bytes(data)
    print(f"{dest.name}: {len(data)} bytes")


def strip(path: Path, size: int | None) -> None:
    lines = path.read_bytes().split(b"\n")
    if b"data-omelette-injected" not in b"\n".join(lines[:8]):
        print(f"{path.name}: no injection")
        return
    ok = (
        lines[2].strip() == b"<head>"
        and lines[3].startswith(b"<style data-omelette-injected>")
        and lines[4].strip() == b"</script>"
        and lines[5].strip() == b""
    )
    if not ok:
        sys.exit(f"{path.name}: injection is not the known three lines - look before stripping")
    data = b"\n".join(lines[:3] + lines[6:])
    expect(size, data, path.name)
    path.write_bytes(data)
    print(f"{path.name}: {len(data)} bytes")


def main() -> None:
    args = sys.argv[1:]
    size = None
    if "--size" in args:
        at = args.index("--size")
        size = int(args[at + 1])
        del args[at:at + 2]
    if len(args) >= 3 and args[0] == "unwrap":
        unwrap([Path(a) for a in args[1:-1]], Path(args[-1]), size)
    elif len(args) >= 2 and args[0] == "strip":
        for name in args[1:]:
            strip(Path(name), size)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
