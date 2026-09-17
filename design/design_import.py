"""Bring Claude Design canvas files into design/ byte-exact.

  unwrap <saved-mcp-result.txt> <dest> [--size N]
      A `mcp__claude_design__read_file` result that was too large for the context is saved
      to disk by the harness. Drop the wrapper and undo the three-character escaping.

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


def unwrap(src: Path, dest: Path, size: int | None) -> None:
    text = src.read_bytes().decode("utf-8")
    head = re.search(r"<untrusted-project-content [^>]*>\n", text)
    tail = text.rfind("\n</untrusted-project-content>")
    if not head or tail < 0:
        sys.exit(f"{src}: wrapper not found")
    if "lines=" in head.group(0) or "truncated" in head.group(0):
        sys.exit(f"{src}: partial read - {head.group(0).strip()}")
    body = text[head.end():tail]
    if re.search(r"&(?!lt;|gt;|amp;)", body):
        sys.exit(f"{src}: raw '&' in an escaped body")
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
    if len(args) == 3 and args[0] == "unwrap":
        unwrap(Path(args[1]), Path(args[2]), size)
    elif len(args) >= 2 and args[0] == "strip":
        for name in args[1:]:
            strip(Path(name), size)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
