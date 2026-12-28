"""변이 시험 — 코드 한 곳을 일부러 틀리게 바꾸고, 테스트가 그것을 잡는지 본다.

왜 있는가 — 새 테스트가 초록이어도 그 테스트가 규칙을 실제로 가르는지는 모른다.
「옛 코드에서 실패」 확인과 함께, 규칙을 지키는 줄을 하나씩 깨뜨려 테스트가 빨개지는지
본다. #231 에 임시 스크립트를 세 번 고쳐 쓰며 13 건을 돌렸다(여러 줄 앵커가 깨지고,
리팩터 뒤 앵커가 사라졌다) — 그 절차를 한 모양으로 고정한다.

명세 = JSON 목록. 항목마다:
  {"name": "짧은 이름", "file": "경로", "old": "한 줄 · 파일에 정확히 한 번",
   "new": "바꿀 것", "test": ["cargo", "test", "-p", "...", "--test", "..."]}
`old` 는 **한 줄이고 유일**해야 한다(여러 줄 앵커는 줄바꿈 · 들여쓰기로 쉽게 어긋난다).
`test` 를 빼면 명세 머리의 `"test"` 를 쓴다: {"test": [...], "mutations": [...]} 모양도 받는다.

판정:
  잡힘   = 테스트가 실패했고 실패한 테스트 이름이 있다
  살아남음 = 테스트가 통과했다 → 테스트가 그 규칙을 가르지 못한다
  깨짐   = 결과 줄이 없다(컴파일 실패 등) · 테스트가 하나도 돌지 않았다(필터 · 기능 플래그)
           → 변이나 명령이 잘못 쓰였다
원본은 바이트 그대로 되돌린다. 돌리는 동안 `<file>.mutate-orig` 에 원본을 두고, 끝나면
지운다 — 그 파일이 남아 있으면 앞 실행이 중간에 죽은 것이니 먼저 되돌리라고 멈춘다.

환경: `PROBE_REQUIRE_DB` 가 없으면 1 로 둔다(DB 스위트가 조용히 스킵되면 모든 변이가
「살아남음」으로 보인다). DB URL 은 호출한 환경의 것을 그대로 쓴다.

쓰는 법 (저장소 루트):
  python .cowork/tools/mutate.py spec.json [이름 …]
하나라도 살아남거나 깨지면 종료 코드 1.
"""

import json
import os
import re
import subprocess
import sys

RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed")
FAILED = re.compile(r"^test (\S+) \.\.\. FAILED")


def load(path):
    spec = json.load(open(path, encoding="utf-8"))
    default_test = None
    if isinstance(spec, dict):
        default_test = spec.get("test")
        spec = spec["mutations"]
    for m in spec:
        m.setdefault("test", default_test)
        if not m.get("test"):
            raise SystemExit(f"{m.get('name')}: test 명령이 없다")
        if "\n" in m["old"]:
            raise SystemExit(f"{m['name']}: old 는 한 줄이어야 한다")
    return spec


def verdict(code, text):
    names = [m.group(1) for m in map(FAILED.match, text.splitlines()) if m]
    results = [m for m in map(RESULT.match, text.splitlines()) if m]
    if not results:
        return "깨짐", names
    if code != 0 and names:
        return "잡힘", names
    if code == 0 and not any(int(m.group(1)) or int(m.group(2)) for m in results):
        return "깨짐", ["테스트가 하나도 돌지 않았다 — 필터 · 기능 플래그를 확인"]
    if code == 0:
        return "살아남음", names
    return "깨짐", names


def mutate(m, env):
    path = m["file"]
    backup = path + ".mutate-orig"
    if os.path.exists(backup):
        raise SystemExit(f"{backup} 가 남아 있다 — 앞 실행이 중간에 죽었다. 원본으로 되돌린 뒤 지우고 다시 돌린다")
    original = open(path, "rb").read()
    text = original.decode("utf-8")
    count = text.count(m["old"])
    if count != 1:
        return "깨짐", [f"old 가 {count} 번 나온다"]
    open(backup, "wb").write(original)
    try:
        open(path, "wb").write(text.replace(m["old"], m["new"]).encode("utf-8"))
        proc = subprocess.run(m["test"], env=env, capture_output=True, text=True,
                              encoding="utf-8", errors="replace")
        return verdict(proc.returncode, proc.stdout + proc.stderr)
    finally:
        open(path, "wb").write(original)
        os.remove(backup)


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    spec = load(sys.argv[1])
    wanted = set(sys.argv[2:])
    env = dict(os.environ)
    env.setdefault("PROBE_REQUIRE_DB", "1")
    bad = 0
    for m in spec:
        if wanted and m["name"] not in wanted:
            continue
        print(f"… {m['name']}", flush=True)
        outcome, names = mutate(m, env)
        shown = ", ".join(names[:5]) + (" …" if len(names) > 5 else "")
        print(f"  {outcome} — {shown}" if shown else f"  {outcome}")
        if outcome != "잡힘":
            bad += 1
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
