"""로컬 게이트(CI 대신)를 한 번에 돌리고, 게이트마다 따로 판정한다.

왜 있는가 — 꼬리표 하나를 빼면 초록이 거짓말을 한다(dev_environment_guide §3-2):
`PROBE_REQUIRE_DB=1` 이 없으면 DB 통합 테스트가 스킵되며 `passed` 로 세어지고,
agent · fleet 은 `serve` 가 없으면 통합 스위트가 통째로 안 돈다. 손으로 붙이면
빠뜨리고, 거른 출력(`| tail`)의 종료 코드는 거른 도구의 것이라 판정이 틀린다(#231).
cargo 는 첫 실패 바이너리에서 멈추므로 `--no-fail-fast` 도 늘 붙인다.

- agent · fleet 테스트는 `serve,insecure-plaintext` — `serve` 만 주면 `fleet-serve.exe` ·
  `agent-serve.exe` 가 TLS 전용으로 덮여 로컬 스택 `-Plaintext` 가 깨진다.
- DB URL 은 환경에 있으면 그것, 없으면 로컬 기본값(`_test` DB). 포트를 여는 테스트가
  있어 Windows 방화벽 「허용」 창이 뜰 수 있다 — 돌리기 전에 Master 에게 알린다.
- 출력 전부는 `--logs`(기본 `target/gates/`)에 게이트마다 한 파일. 화면에는 표만.
- `test-workspace` 는 로봇 · runtime · 장치 크레이트(Pulse 코드)까지 돈다 — 로봇 쪽 merge 의
  범위 게이트 = `--only fmt,clippy,clippy-all-features,clippy-robot-no-default,test-workspace`.
  손으로 `cargo test --workspace` 를 돌리면 위 DB URL 이 빠져 Solution 스위트가
  `PROBE_REQUIRE_DB` 방어 단언으로 전부 실패한다(#401 · 304 건) — 늘 이 도구로.

쓰는 법 (저장소 루트):
  python .cowork/tools/gates.py                      # 전부
  python .cowork/tools/gates.py --only fmt,clippy    # 고른 것만
  python .cowork/tools/gates.py --skip client        # 묶음 이름으로 빼기
  python .cowork/tools/gates.py --list
하나라도 실패하면 종료 코드 1.
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
import time
import urllib.parse

DEFAULT_ENV = {
    "TEST_DATABASE_URL": "postgresql://probe:probe@127.0.0.1:5432/probe_solution_test",
    "TEST_FLEET_DATABASE_URL": "postgresql://probe:probe@127.0.0.1:5433/probe_fleet_test",
    "PROBE_REQUIRE_DB": "1",
}

SERVE = ["--features", "serve,insecure-plaintext"]

# (이름, 묶음, 명령, 작업 폴더, 판정 방식)
GATES = [
    ("fmt", "rust", ["cargo", "fmt", "--all", "--", "--check"], ".", "exit"),
    ("clippy", "rust", ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"], ".", "exit"),
    ("clippy-all-features", "rust",
     ["cargo", "clippy", "--workspace", "--all-targets", "--all-features", "--", "-D", "warnings"], ".", "exit"),
    ("test-solution", "rust", ["cargo", "test", "-p", "probe-solution-server", "--tests", "--no-fail-fast"], ".", "cargo"),
    ("test-agent", "rust", ["cargo", "test", "-p", "probe-agent-server", *SERVE, "--no-fail-fast"], ".", "cargo"),
    ("test-fleet", "rust", ["cargo", "test", "-p", "probe-fleet-server", *SERVE, "--no-fail-fast"], ".", "cargo"),
    ("clippy-robot-no-default", "rust",
     ["cargo", "clippy", "-p", "probe-robot-server", "--no-default-features", "--all-targets", "--", "-D", "warnings"],
     ".", "exit"),
    ("test-workspace", "rust", ["cargo", "test", "--workspace", "--no-fail-fast"], ".", "cargo"),
    ("tsc", "client", ["npx", "tsc", "-b", "--force"], "client", "exit"),
    ("eslint", "client", ["npx", "eslint", "."], "client", "exit"),
    ("vitest", "client", ["npx", "vitest", "run"], "client", "vitest"),
]

RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed")
FAILED = re.compile(r"^test (\S+) \.\.\. FAILED")
VITEST = re.compile(r"^\s*Tests\s+(?:(\d+) failed \| )?(\d+) passed")


def summary(kind, text):
    """(통과 수, 실패 수, 바이너리 수, 실패한 테스트 이름) — 판정 방식이 `exit` 면 None."""
    if kind == "cargo":
        passed = failed = binaries = 0
        names = []
        for line in text.splitlines():
            m = RESULT.match(line)
            if m:
                passed += int(m.group(1))
                failed += int(m.group(2))
                binaries += 1
            m = FAILED.match(line)
            if m:
                names.append(m.group(1))
        return passed, failed, binaries, names
    if kind == "vitest":
        clean = re.sub(r"\x1b\[[0-9;]*m", "", text)
        for line in clean.splitlines():
            m = VITEST.match(line)
            if m:
                return int(m.group(2)), int(m.group(1) or 0), None, []
        return 0, 0, None, []
    return None


def upper_drive(path):
    """The absolute form of `path` with its drive letter upper-cased.

    vitest started under a lower-case drive (`d:\\...`, as VS Code hands the
    shell) loads its own module twice and fails every test file; the same run
    under `D:\\...` passes.
    """
    drive, rest = os.path.splitdrive(os.path.abspath(path))
    return drive.upper() + rest


def run(gate, logs, env):
    name, _, cmd, cwd, kind = gate
    exe = shutil.which(cmd[0]) or cmd[0]
    started = time.monotonic()
    proc = subprocess.run([exe, *cmd[1:]], cwd=upper_drive(cwd), env=env, capture_output=True,
                          text=True, encoding="utf-8", errors="replace")
    seconds = time.monotonic() - started
    text = proc.stdout + proc.stderr
    log = os.path.join(logs, f"{name}.log")
    with open(log, "w", encoding="utf-8") as f:
        f.write(text)
    counts = summary(kind, text)
    ok = proc.returncode == 0
    if counts is not None and counts[1] > 0:
        ok = False
    # 결과 줄이 하나도 없는 cargo 실행 = 빌드가 깨졌거나 아무것도 안 돌았다.
    if kind == "cargo" and counts[2] == 0:
        ok = False
    return {"name": name, "ok": ok, "exit": proc.returncode, "seconds": seconds, "log": log, "counts": counts}


SCRATCH_LEFT = ("SELECT datname FROM pg_database WHERE starts_with(datname, 'probe_scratch_') "
                "AND datname NOT IN (SELECT datname FROM pg_stat_activity WHERE datname IS NOT NULL)")


LOCAL_HOSTS = {"127.0.0.1", "localhost", "::1"}


def leftover_scratch(url):
    """`url`(시험 DB) 서버에 연결 없이 남은 Solution 전용 시험 DB 이름 목록 — 확인할 수 없으면 None.

    전용 DB 는 시험이 패닉해도 지워지지만 프로세스가 강제로 죽으면 남는다. 다음 실행이 시작할 때
    1 시간 넘은 것을 쓸어 내므로(`tests/common/mod.rs` `sweep_abandoned_scratch`) 여기서는 세기만 한다.
    연결이 있는 것은 옆에서 도는 다른 게이트의 몫이라 세지 않는다. 다만 막 만들어 아직 접속하지 않은
    옆 실행의 DB 는 섞일 수 있다 — 이 목록은 관측이지 소유 증명이 아니다.

    조회는 로컬 스택의 `probe-postgres` 컨테이너로 한다. 시험 서버가 그 컨테이너(로컬 · 5432)가
    아니면 다른 서버를 세게 되므로 None. WSL 안의 `docker` 는 실행되지 않는 스크립트라 `docker.exe` 도 본다.
    """
    parts = urllib.parse.urlsplit(url)
    if parts.hostname not in LOCAL_HOSTS or (parts.port or 5432) != 5432:
        return None
    for name in ("docker", "docker.exe"):
        docker = shutil.which(name)
        if not docker:
            continue
        try:
            proc = subprocess.run([docker, "exec", "probe-postgres", "psql", "-U", parts.username or "probe",
                                   "-d", "postgres", "-Atc", SCRATCH_LEFT], capture_output=True, text=True)
        except OSError:
            # 찾았지만 실행되지 않는 도구(형식 오류 · 권한)는 종료 코드로 실패한 도구와 같이 다음 후보로 넘긴다.
            continue
        if proc.returncode == 0:
            return proc.stdout.split()
    return None


def main():
    parser = argparse.ArgumentParser(description="로컬 게이트를 돌리고 게이트마다 판정한다")
    parser.add_argument("--only", help="쉼표로 가른 게이트 · 묶음 이름")
    parser.add_argument("--skip", help="쉼표로 가른 게이트 · 묶음 이름")
    parser.add_argument("--logs", default=os.path.join("target", "gates"))
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()

    if args.list:
        for name, group, cmd, cwd, _ in GATES:
            print(f"{name:<22} {group:<7} ({cwd}) {' '.join(cmd)}")
        return 0

    def picked(names):
        return {n.strip() for n in names.split(",") if n.strip()} if names else set()

    only, skip = picked(args.only), picked(args.skip)
    known = {g[0] for g in GATES} | {g[1] for g in GATES}
    unknown = (only | skip) - known
    if unknown:
        print(f"모르는 이름: {', '.join(sorted(unknown))} — --list 로 확인", file=sys.stderr)
        return 2
    gates = [g for g in GATES
             if (not only or g[0] in only or g[1] in only) and g[0] not in skip and g[1] not in skip]

    env = dict(os.environ)
    for key, value in DEFAULT_ENV.items():
        env.setdefault(key, value)
    os.makedirs(args.logs, exist_ok=True)
    print(f"DB = {env['TEST_DATABASE_URL'].rsplit('@', 1)[-1]} · {env['TEST_FLEET_DATABASE_URL'].rsplit('@', 1)[-1]}"
          f" · PROBE_REQUIRE_DB={env['PROBE_REQUIRE_DB']} · 로그 = {args.logs}")

    results = []
    for gate in gates:
        print(f"… {gate[0]}", flush=True)
        results.append(run(gate, args.logs, env))

    print()
    print(f"{'gate':<22} {'verdict':<7} {'exit':>4} {'passed':>6} {'failed':>6} {'binaries':>8} {'secs':>6}")
    for r in results:
        counts = r["counts"]
        passed, failed, binaries = ("", "", "") if counts is None else (
            counts[0], counts[1], "" if counts[2] is None else counts[2])
        print(f"{r['name']:<22} {'pass' if r['ok'] else 'FAIL':<7} {r['exit']:>4} {passed!s:>6} {failed!s:>6}"
              f" {binaries!s:>8} {r['seconds']:>6.0f}")
    for r in results:
        if not r["ok"]:
            names = r["counts"][3] if r["counts"] else []
            listed = (": " + ", ".join(names[:10]) + (" …" if len(names) > 10 else "")) if names else ""
            print(f"  ✗ {r['name']} — {r['log']}{listed}")
    if any(r["name"] == "test-solution" for r in results):
        left = leftover_scratch(env["TEST_DATABASE_URL"])
        if left is None:
            print("  ? 남은 전용 시험 DB — 확인 불가(시험 서버가 로컬 probe-postgres 가 아니거나 docker 를 못 부름)")
        elif left:
            print(f"  ! 남은 전용 시험 DB {len(left)} 개(연결 없음 · 다음 실행이 1 시간 뒤 쓸어 냄): "
                  + ", ".join(left[:5]) + (" …" if len(left) > 5 else ""))
    return 0 if all(r["ok"] for r in results) else 1


if __name__ == "__main__":
    sys.exit(main())
