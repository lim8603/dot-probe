"""Probe 의 버전을 저장소 전체에서 한 번에 올린다.

    python .cowork/tools/bump_version.py 0.1.1

지금 버전은 `client/package.json` 에서 읽는다. 고치는 곳 = 워크스페이스 크레이트의
`Cargo.toml` 과 `Cargo.lock` · 콘솔 `package.json` 과 lock · 커밋된 `openapi.json` 둘 ·
README 와 SECURITY 의 판 이름. `vendor/` 와 다른 패키지의 같은 숫자는 건드리지 않는다.
한 곳이라도 기대한 모양이 아니면 아무것도 쓰지 않고 멈춘다.

올린 뒤 `client/` 에서 `npm run gen:wasm` 을 돌려 함께 커밋한다 — 콘솔의 지도 커널은 만든
소스의 해시를 지니고, 그 소스에 크레이트 버전이 들어 있어 시험이 어긋남을 잡는다.
"""

import json
import re
import subprocess
import sys

SEMVER = re.compile(r"\d+\.\d+\.\d+")


def read(path):
    with open(path, "rb") as f:
        return f.read().decode("utf-8")


def swap(text, old, new, count, path):
    found = text.count(old)
    if found != count:
        sys.exit(f"{path}: 「{old.strip()}」 이 {count} 곳이어야 하는데 {found} 곳")
    return text.replace(old, new)


def main():
    if len(sys.argv) != 2 or not SEMVER.fullmatch(sys.argv[1]):
        sys.exit(__doc__)
    new = sys.argv[1]
    old = json.loads(read("client/package.json"))["version"]
    if tuple(map(int, new.split("."))) <= tuple(map(int, old.split("."))):
        sys.exit(f"{new} 은 지금 버전 {old} 보다 높지 않다")

    out = {}
    names = []
    tracked = subprocess.run(
        ["git", "ls-files", "Cargo.toml", "*/Cargo.toml"],
        capture_output=True, text=True, check=True,
    ).stdout.split()
    for path in tracked:
        text = read(path)
        name = re.search(r'^\[package\]\nname = "([^"]+)"\n', text, re.M)
        if path.startswith("vendor/") or not name:
            continue
        names.append(name.group(1))
        out[path] = swap(text, f'\nversion = "{old}"\n', f'\nversion = "{new}"\n', 1, path)

    lock = read("Cargo.lock")
    for name in names:
        entry = f'name = "{name}"\nversion = "{{}}"\n'
        lock = swap(lock, entry.format(old), entry.format(new), 1, "Cargo.lock")
    out["Cargo.lock"] = lock

    head = f'"name": "client",\n{{}}"version": "{{}}",\n'
    for path, indents in (("client/package.json", None), ("client/package-lock.json", ("  ", "      "))):
        text = read(path)
        if indents is None:
            text = swap(text, f'\n  "version": "{old}",\n', f'\n  "version": "{new}",\n', 1, path)
        else:
            for pad in indents:
                text = swap(text, head.format(pad, old), head.format(pad, new), 1, path)
        out[path] = text

    for path in ("servers/fleet/openapi.json", "servers/solution/openapi.json"):
        out[path] = swap(read(path), f'\n    "version": "{old}"\n', f'\n    "version": "{new}"\n', 1, path)

    out["README.md"] = swap(
        swap(read("README.md"), f"(`v{old}`)", f"(`v{new}`)", 1, "README.md"),
        f"**Pre-release ({old}).**", f"**Pre-release ({new}).**", 1, "README.md",
    )
    out["SECURITY.md"] = swap(
        read("SECURITY.md"), f"**Probe {old} is a pre-release.**", f"**Probe {new} is a pre-release.**", 1, "SECURITY.md",
    )

    for path, text in out.items():
        with open(path, "wb") as f:
            f.write(text.encode("utf-8"))
    print(f"{old} → {new} · 크레이트 {len(names)} · 파일 {len(out)} · 이어서 client/ 에서 npm run gen:wasm")


if __name__ == "__main__":
    main()
