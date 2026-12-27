# 도구/환경 운영 가이드 (Tooling Environment Guide)

> 도구별 실행 제약, 진입점 동기화, 네트워크 의존 운영을 분리해 관리하는 가이드

---

## 목적

- `session_protocol.md`는 세션 공통 흐름과 불변 규칙만 유지한다.
- 이 문서는 자동승인, 진입점 동기화, 업그레이드처럼 **도구/환경에 따라 달라질 수 있는 운영 지시**를 다룬다.
- 도구별 시작 예시는 `.cowork/README.md`에 두고, 진입점에는 작업 판단에 필요한 최소 지시만 둔다.

---

## 배치 원칙

| 주제 | 기본 기준 문서 | 메모 |
|------|----------------|------|
| 세션 시작, 브리핑, 모드 선택, 종료 | `session_protocol.md` | 도구 공통 프로토콜 |
| 도구별 시작 프롬프트와 예시 | `.cowork/README.md` | 진입점에는 공통 실행 경계만 둔다 |
| 역할 좌석 실행 방식(페르소나/독립 서브에이전트), 사용 모델 | `role_realization.md` + 현재 도구 진입점 문서 | 독립 서브에이전트·다중 모델 지원은 도구 역량에 따라 다름 |
| 4대 진입점 동기화 기준 | `tooling_environment_guide.md` | 공통 컨텍스트가 바뀔 때 함께 검토 |
| 좌석 사이 메일 · 깨우기 (Orca) | `tooling_environment_guide.md` §6 | 도구 = `.cowork/tools/seat.py` · 네 좌석(Forge · Pulse · Lux · Sage)이 모두 같은 명령을 쓴다 |
| 프레임워크 업그레이드 실행 경로 | `tooling_environment_guide.md` | 네트워크/오프라인 분기 포함 |
| 버전 체인, 파일 분류, 단계별 적용 기준 | `upgrade_manifest.md` | 릴리즈별 authoritative source |

---

## 1. 도구별 승인과 실행 제약

- 자동승인은 필수 전제가 아니다. 지원하지 않거나 Human이 원치 않으면 수동 승인 흐름으로 계속 진행한다.
- 세션 시작 시 도구 제약 때문에 막히더라도 공통 프로토콜은 유지한다. 확인이 필요한 것은 승인 방식, 파일/쉘 실행 가능 여부, 네트워크 접근 가능 여부, 장기 실행 제약이다.
- 도구별 설정 예시가 필요하면 `.cowork/README.md`에서 해당 도구 항목을 사용한다. 한 도구의 명령이나 UI 옵션을 공통 프로토콜에 복사하지 않는다.
- 자동승인이나 유사 설정을 권장하더라도, Human 확인은 1회만 요청하고 거절되면 반복하지 않는다.

## 2. 진입점 동기화 규칙

진입점에는 안정적인 프로젝트 식별·문서 경로·공통 실행 경계만 둔다. Phase, 활성 Task, 다음 Milestone, 배포 버전은 `project_state.md`에서 읽으며 진입점에 복제하지 않는다. 실제 기술 스택은 `tech_stack.md`를 기준으로 한다. 재개 시 진입점 요약이 기준 문서와 충돌하면 근거를 확인해 오래된 요약을 링크로 교체한다.


- 4대 진입점 파일은 같은 `.cowork/` 공유 기준 문서를 각 도구에 맞게 노출하는 짧은 안내문이다. 현재 상태와 기술 스택의 값은 복제하지 않는다.
- 아래 항목이 바뀌면 4대 진입점 전체를 함께 검토한다.
  - 프로젝트명, 핵심 문서, 주 언어/문서 언어 정책
  - Phase 표현 방식, 브리핑 흐름, 요청 의도별 실행 규칙
  - 기술 스택 기준 문서 경로, 핵심 워크플로우, 업그레이드/릴리즈 안내
  - 다른 도구와 공유해야 하는 자동화 문구
- 도구 전용 시작 예시는 `.cowork/README.md`에서 관리한다. 공통 계약이 바뀌면 4대 진입점을 동기화한다.
- 진입점 변경이 발생하면 기록이 필요한 작업의 세션 로그 또는 릴리즈 기록에 변경 이유를 남긴다.

---

## 3. 프레임워크 업그레이드 운영

### 트리거

- Human이 프레임워크 업그레이드를 요청한다. 단어 언급만으로 실행하지 않는다.

### 기준 문서

- 실행 경로와 환경별 분기: `01_cowork_protocol/tooling_environment_guide.md`
- 현재 설치 버전과 대상 버전 판정, 파일 분류: `.cowork/upgrade_manifest.md`

### 공통 운영 규칙

1. 먼저 현재 프로젝트의 `.cowork/upgrade_manifest.md`에서 설치된 `Version`을 읽는다.
2. 네트워크 접근이 가능하면 GitHub API로 최신 릴리즈를 조회한다.
   - `GET https://api.github.com/repos/lim8603/cowork-context-framework/releases/latest`
3. 네트워크 접근이 불가하면 `.cowork/.upgrade/archives/v{버전}/`에 수동 배치한 zip을 사용한다.
4. 대상 릴리즈의 `upgrade_manifest.md`를 읽고 `Version`과 `From`을 확인한 뒤, 항상 `From` 체인으로 인접/건너뛰기 업그레이드를 판정한다.
5. 건너뛰기 업그레이드는 최신 버전 직행 적용보다 **중간 버전 순차 적용**을 우선한다.
6. 적용 전에 `.cowork/.upgrade/upgrade_plan_v{from}_to_v{to}.md`를 만들고, 검증된 순서와 해제 경로를 기록한다.
7. 각 단계는 매니페스트의 `ADD / REPLACE / MERGE / SKIP` 분류대로 적용한다.
8. `MERGE`가 필요하거나 판단이 어려운 경우는 Human 승인 후 적용한다.
9. 프로젝트가 채운 데이터는 보존하고, 프레임워크 구조와 규칙만 갱신한다.
10. 업그레이드 전에는 git commit을 권장하고, 계획 파일과 결과 로그는 검증이 끝날 때까지 `.cowork/.upgrade/`에 유지한다.

---

## 4. 유지 보수 체크

- 도구별 설정 예시가 바뀌면: 해당 진입점 문서만 먼저 갱신한다.
- 공통 운영 경계가 바뀌면: `session_protocol.md`, 이 문서, `document_role_inventory.md`, `document_change_impact_matrix.md`, 필요 시 `upgrade_manifest.md`를 함께 본다.
- 경로/파일 구조가 바뀌면: 4대 진입점과 `upgrade_manifest.md`까지 포함해 동기화한다.

---

## 5. 세션 규율 강제 (Enforcement Hooks) — F-10

> `session_protocol.md`의 세션 시작 체크·자동 기록 규칙은 대부분 **AI의 자발적 준수**에 의존한다(모델·컨텍스트에 따라 조용히 깨질 수 있다). 되돌리기 어려운 규율은 도구의 **훅(hook)** 으로 기계적 강제를 걸 수 있다.

### 강제 가능한 체크 (예)

| 체크 | 근거 규칙 | 강제 아이디어 |
|------|-----------|---------------|
| 작업 로그 생성 여부 | `session_protocol.md` §자동 기록 1 | 기록이 필요한 작업일 때만 로그 존재를 확인. 읽기 전용 요청은 제외 |
| 라이브 상태 문서 크기 예산 | F-05 | 훅이 `project_state.md`+`my_state.md` 크기를 측정, 예산 초과 시 R1/R2 하베스트 권고 표시 |
| 이월 항목 확인 | F-02 | 작업 미지정 브리핑에는 이월을 포함하고, 특정 작업에서는 관련 항목과 트리거가 도래한 항목을 확인 |
| openapi/스키마 드리프트 | 프로젝트별 | 커밋 전 훅이 재생성 diff=0 확인(계약 있는 프로젝트) |
| 커밋 메시지 컨벤션 | decision matrix | commit-msg 훅으로 접두사 검증 |

### Probe 에 설치된 강제 (Claude Code 훅 · #239)

| 훅 | 자리 | 동작 |
|----|------|------|
| Stop — 한국어 답 판정 | `~/.claude/hooks/korean_reply_check.py`(전역 · 저장소 밖) | 마지막 답의 산문(코드 · 경로 제외)에 한글이 거의 없으면 한 번 막고 다시 쓰게 한다. 판정 못 하면 통과(fail-open) |
| PreToolUse(Bash) | `.claude/hooks/git_guard.py` | `commit --amend` · `rebase` 거부(다른 세션과 같은 작업 트리) · `git commit` 직전 최근 로그 · status 첨부 · `git push` 직전 head 마커(본문 포함) · 미푸시 · 코드 파일 수 |
| PreToolUse(Edit · Write) | `.claude/hooks/comment_skill_gate.py` | 세션 첫 코드 편집인데 전역 `code-comments` 스킬을 안 불렀으면 한 번 막고 안내 |
| SessionStart | `.claude/hooks/memory_hygiene.py` · `review.py pull` | 자동 메모리 폴더가 기준(파일 25 · 색인 6 KB · 색인 한 줄 200 B · 고아 파일 · 마지막 정리 뒤 32세션)을 넘을 때만 한 줄 · 리뷰 보고서 반입 |

등록은 `.claude/settings.local.json`(git 제외)과 `~/.claude/settings.json` 에 있다. 다른 도구(Codex · Gemini)에는 같은 강제가 없으므로 규칙 본문은 진입점 · 기준 문서에 그대로 둔다.

### 운영 원칙

- **강제 수단은 도구·환경에 따라 다르다.** 구체 구현(에이전트 훅, git 훅, CI 잡)은 현재 도구의 진입점 문서(`CLAUDE.md` 등)와 저장소 설정에 둔다. 이 문서는 "무엇을 강제할 수 있는가"의 목록과 배치 원칙만 정의한다.
- 예시(도구 비종속): git `pre-commit`/`commit-msg` 훅, CI 잡, 에이전트 세션 시작/종료 훅.
- 훅은 **차단이 아니라 기본 권고**로 시작한다(fail-closed가 필요한 항목만 차단). 오탐이 세션을 막으면 규율이 우회된다.
- 강제 항목을 추가/변경하면 세션 로그와, 도구 공통 계약이 바뀐 경우 4대 진입점을 함께 갱신한다.

---

## 6. 좌석 사이 메일 · 깨우기 (Orca) — #511 Master 지시

> 개발 환경이 **Orca** 로 바뀌었다(2026-11-28). Orca 메일은 Claude 끼리만 통하던 `ListAgents` · `SendMessage` 와 달리 **다른 회사 모델(Codex · Gemini)의 리뷰 세션과도 통하고**, 메일을 받은 세션이 끝난(done) 상태여도 **새 턴을 열어 깨운다**(CLI 도움말 「send = always wakes the recipient」 · dot-tools 에서 Claude ↔ Codex 왕복 확인 2026-11-28 · Probe 왕복 확인 #511 = Forge `seat.py wake pulse` 가 세션을 띄움 → Pulse `seat.py send forge` → 일하던 Forge 의 턴 안에 도착 → Forge `reply` 성공). 받는 세션이 일하는 중이면 메일은 그 턴 안에 끼어 들어오고, 끝난 세션이면 새 턴을 연다. 이 절이 네 좌석의 공통 계약이고, 진입점 · 좌석 프로필 · 리뷰어 계약은 여기를 가리킨다.

### 좌석 = Orca 작업 공간

| 좌석 | 작업 공간 이름 | 폴더 | 세션을 띄울 때의 에이전트 |
|------|----------------|------|---------------------------|
| Forge (메인) | `forge` | `dot-probe` | Claude |
| Pulse (로봇) | `pulse` | `dot-probe-pulse` | Claude |
| Lux (프런트엔드) | `lux` | `dot-probe-lux` | Claude |
| Sage (리뷰 클론 · PROP-006) | `sage` | `dot-probe-sage` | **Codex**(Master #511 · 다른 회사 모델 · Master 가 다른 모델로 연 세션이 있으면 그 세션이 먼저) |

좌석은 폴더로 가린다(세션 이름 · 탭 이름은 매번 바뀐다). 네 폴더는 같은 부모 폴더 아래의 형제다.

### 도구 — `python .cowork/tools/seat.py`

| 명령 | 하는 일 |
|------|---------|
| `list` | 네 좌석의 세션 · 상태 · 열림(`open`) / 마감(`closed`) · 채팅 이름(자기 세션은 뺀다) |
| `who <좌석>` | 그 좌석의 가장 최근 **열린** 세션 주소 |
| `send <좌석> --subject S --body-file F [--type T]` | 메일을 보낸다(기본 `status`). 열린 세션이 없으면(전부 마감 포함) 보내지 않고 실패로 끝난다 |
| `wake <좌석> --subject S --body-file F [--type T] [--agent A] [--effort E]` | 열린 세션이 있으면 가장 최근 것에 메일(기본 `dispatch`), 모두 마감이거나 없으면 그 좌석에 새 세션을 띄우고 본문을 첫 프롬프트로 준다(에이전트 = 위 표 · `--agent` 로 바꿈). **새 세션의 추론 강도는 언제나 높음(`high`)이다**(Master 2026-12-28) — 도구가 스스로 붙이고, `orca agent launch` 를 직접 쓸 때는 `--model <id> --effort high` 를 함께 적는다(모델 없이 강도만 주면 Orca 가 거절한다). 빠뜨리면 Orca 의 기본값인 중간으로 뜬다 |
| `hosts` | 짝지은 다른 PC(아래 §다른 PC)마다 작업 공간 · 떠 있는 에이전트 · 터미널. 닿지 않는 PC 는 이유를 적고 넘어간다 |
| `name <좌석\|self> N` · `send` · `wake` 의 `--name N` | 좌석 채팅의 이름을 지금 하는 일로 바꾼다(아래 §세션 이름). `self` = 부른 세션 자신. **`--name` 은 받는 좌석의 이름이라 Forge 만 쓴다** — 다른 좌석이 쓰면 보내지 않고 거절한다(#512 Pulse 가 `send forge --name` 으로 Forge 이름을 바꾼 일 · 자기 이름은 `name self`). 이름 바꾸기가 거절돼도 메일 · 기동은 이미 나간 것이라 경고만 찍는다 |

- 본문은 **Write 도구로 파일에 쓰고** `--body-file` 로 넘긴다(heredoc · here-string 금지 — Orca 안내서 · 전역 지침).
- 실패하면 **다시 보내지 않는다** — 메일이 두 번 가거나 에이전트가 둘 뜰 수 있다. 출력된 Orca 응답대로 하거나 Master 에게 알린다.
- 회신은 받은 메일 끝에 붙어 오는 `[Reply: orca orchestration reply --id … --from … --body "..."]` 줄을 그대로 쓰되 `--body` 대신 `--body-file F` 를 준다(Orca 실행 파일 = 환경 변수 `ORCA_CLI_COMMAND` · Windows 는 `orca.cmd` 가 아니라 `orca.exe`). 회신도 받는 세션을 깨운다.
- 다른 에이전트의 터미널에 `orca terminal send` 로 글자를 쳐 넣지 않는다 — 메일만 쓴다.

### 세션 이름 (#512 Master)

좌석 세션의 채팅 이름은 **지금 하는 일**을 보인다(Master #512 「각 좌석의 새로 시작되는 세션들의 세션 이름은 MS, TASK, STEP 번호 표기로, 일이 확정되거나 변경될 때마다」). 이름은 Orca 의 탭 · 사이드바 · 세션 기록 · 짝지은 휴대폰에 같이 보인다.

- **형식** = `<좌석> #<세션 번호> · MS-NNN · TASK-NNN S<n>` — 예: `Lux #514 · MS-007 · TASK-214 S2` · `Pulse #515 · MS-005 · TASK-222 S7`. STEP 은 Task 문서의 하위 작업 번호(S0 · S1 …)다. 없는 칸은 뺀다. Task 밖의 일은 그 일의 이름으로 — `Forge #512 · 리뷰 2026-11-29 001 R2` · `Pulse #513 · 대기` · `Lux #514 · 리뷰 2026-11-29 002 · merge 대기`. Sage 는 세션 번호 대신 받은 REQ 번호(`Sage · REQ-148`)나 `Sage · 대기`.
- **언제** = 일이 정해질 때 · 바뀔 때마다(시작해 일을 고른 때 · 다음 STEP 으로 넘어갈 때 · merge 요청을 보내고 기다릴 때 · 대기로 들어갈 때).
- **누가** = ① Forge 가 좌석에 일을 보낼 때 `seat.py wake|send <좌석> … --name "<이름>"` 으로 그 좌석 이름도 바꾼다 ② 좌석이 스스로 일을 바꿀 때는 `seat.py name self "<이름>"`(= `orca chat rename --name`) ③ Forge 자신도 같다.
- **마감** = 다시 쓰지 않을 세션은 세션 번호 바로 뒤에 「마감」을 넣는다 — `Forge #519 · 마감 · MS-006 · TASK-220` · `Pulse #518 · 마감 · TASK-222 S7 merge` · `Sage · 마감 · 리뷰 인계`(Master #521). 붙이는 때 = 전역 규칙(Master 가 끝났다고 할 때 · 인계로 새 세션에 넘길 때).
- 이름은 표시이지만 **좌석 · 번호 바로 뒤 칸의 「마감」은 `seat.py` 가 읽는다** — 마감 세션에는 메일을 보내지 않는다(아래 §작업 시작). 다른 칸의 「마감」(`Forge #521 · 300b 판정 마감`)은 하는 일의 설명이라 열린 세션이다. 무엇을 하는지의 정본은 지금처럼 📨 · 🖌 칸과 세션 로그다.

### 작업 시작 = Forge 하나만 (Master #521)

Master 는 작업을 시작할 때 **Forge 세션만** 브리핑 · 시작시킨다. 좌석(Pulse · Lux · Sage)을 여는 일은 Forge 몫이다.

1. Forge 는 브리핑을 마치고 일을 나눌 때 `seat.py list` 로 좌석마다 열린 세션이 있는지 본다.
2. 맡길 일이 있는 좌석에 `seat.py wake <좌석> --subject … --body-file … --name "<이름>"` 을 보낸다 — **열린 세션이 있으면 그 세션을 쓰고, 모두 마감이면 새 세션을 띄운다**(도구가 가른다). 본문 = 📨 · 🖌 칸 · REQ 를 가리키는 지시.
3. 맡길 일이 없는 좌석은 깨우지 않는다(상태 한 줄은 열린 세션에만 `send`).
4. 지시 전에 그 일이 이미 끝났는지 원장 · Task 문서 · `git log` 로 본다(전역 규칙 · #521 Lux 에 끝난 일을 보낸 실수).

### 닫기 먼저 · 호스트 창 (Master #521 · 세 좌석 토론)

진행이 느려진 원인을 세 좌석과 토론한 결론(세션 로그 #521 「토론」 · 2026-12-02): 새 일보다 **끝내는 속도**가 떨어졌다(Task Done 10/10 – 10/29 = 25 → 10/30 – 12/2 = 11 · In Progress 21). 그래서 —

1. **진행 상한 = 좌석마다 조각 하나.** 조각은 merge + 원장 · Task 문서 갱신까지 가야 끝이다. 새 조각을 열기 전에 닫을 수 있는 기존 조각부터 닫는다. Forge 는 지시 칸(📨 · 🖌)에 좌석마다 「지금 조각 하나 · 다음 후보」만 둔다.
2. **작은 몫은 쪼개지 않는다.** 한 Task 가 세 좌석에 걸칠 때 화면 문구 · 생성물처럼 작은 몫은 계약 커밋 때 메인이 함께 넣어, 마지막 한 조각 때문에 Done 이 밀리지 않게 한다(#521 S5b = Lux 문구 하나로 In Progress 가 남았던 일).
3. **측정 창은 밤에 고정한다.** 기준선을 이 PC 에서 쟀으므로 규모 판(TASK-220 · 300 대 ≈ 2 시간 20 분)은 이 PC 에서 돌리되, 사람이 없는 밤 창에 사람 없이 끝까지 도는 판 스크립트(`chain-*.sh`)로 띄운다. 낮의 측정은 판정에 꼭 필요한 짧은 판만.
4. **측정 창 동안에도 멈추지 않는 일** — Pulse 의 RT PC 빌드 · 게이트(다른 기계) · Sage 와 Lux 의 빌드 · 재현 · e2e 는 짝지은 노트북(`laptop` · 아래 §다른 PC)으로 옮겨 돌릴 수 있다. Forge 는 측정 창을 열 때 지시 칸에 「이 창 동안 할 일」을 함께 적는다.
5. **지시 메일에는 develop 해시를 적는다** — Forge 의 `seat.py send` · `wake` 가 본문 끝에 `develop = <해시>` 줄을 스스로 붙인다. 좌석은 그 해시 위에서 갈라지고, 지시 칸의 항목이 이미 끝났으면 merge 때 Forge 가 「끝남 `<merge 해시>`」로 바꾼다.

### 메일 종류

| `--type` | 쓰는 때 | 예 |
|----------|---------|----|
| `status` | 시점 신호 · 상태 한 줄(답이 필요 없음) | 시작 · 마감 끝 · 스택 올림 · 측정 시작/끝 · 리뷰 보고서 finish |
| `dispatch` | 일을 맡긴다 | 메인이 📨 · 🖌 칸을 갱신했다 · 리뷰 요청(REQ) |
| `merge_ready` | 좌석 브랜치가 merge 를 기다린다 | Pulse · Lux → Forge(브랜치 · 커밋 · 게이트 결과) |
| `question` | 답을 받아야 다음으로 간다 | 사실 확인 · Master 결정 감을 메인에 넘김 |
| `handoff` | 일을 통째로 넘기고 손을 뗀다 | 세션 전환 때 |

### 흐름

1. **시작** — 모든 좌석은 첫 도구 호출 묶음에서 `seat.py list` 로 다른 좌석을 보고, 좌석 세션(Pulse · Lux)은 Forge 에, Forge 는 떠 있는 Pulse · Lux 에 `status` 한 줄(브랜치 · 미푸시 · 다음 작업 · 남은 스택 프로세스)을 보낸다. 상대가 없으면 그대로 진행한다.
2. **지시(Forge → 좌석)** — 무엇을 · 어떤 순서로는 지금처럼 `project_state.md` 📨 · 🖌 칸에 쓰고, `seat.py wake <좌석> --type dispatch` 로 「칸을 갱신했다 · 첫 일」을 보낸다. 좌석 세션이 없으면 `wake` 가 띄운다 — 띄우기 전에 그 일이 이미 끝났는지(Task 문서 · `git log`)와 **호스트 자원 창**(판 · 측정 · 빌드 · e2e 가 겹치지 않는지 · 메모리 `real-fleet-drill`)을 본다. 측정 중에는 빌드할 좌석을 깨우지 않는다.
3. **끝(좌석 → Forge)** — 좌석은 일을 마치면 `merge_ready`(브랜치 · 커밋 · 게이트) 또는 `status`(쉬는 상태)를 Forge 에 보내고 턴을 끝낸다. Master 결정이 필요한 것은 세션 로그에 적고 `question` 으로 Forge 에 넘긴다(메인이 모아 한 번에 하나씩 묻는다).
4. **리뷰(Forge ↔ Sage)** — Forge 가 REQ 를 쓰고 커밋한 뒤 `seat.py wake sage --type dispatch` 로 보낸다(본문 = REQ 번호 · 「`review.py sync` 부터 · 끝나면 이 메일에 reply」). Sage 세션이 없으면 `wake` 가 Codex 세션을 띄운다. Sage 는 `review.py finish` 뒤 **받은 메일에 `reply`**(요청이 메일로 오지 않았으면 `seat.py send forge`) — 본문 = 보고서 경로 · 지적 건수(심각도별) · 가장 높은 1 – 3 건 한 줄씩(보고서에서 옮긴다). Forge 는 회신을 받으면 `review.py pull` → 판정 → 좌석 몫을 `dispatch` 로 넘긴다. Sage 도 `cargo check` · `clippy` 를 돌리므로 측정 창에는 깨우지 않는다.
5. **보낸 뒤에는 턴을 끝낸다** — 회신은 메일로 와서 이 세션을 깨운다. 기다리며 `list` · `check` 를 되풀이하지 않는다.

### 다른 PC — 좌석이 빌려 쓰는 자원 (#512 Master)

**좌석은 언제나 이 PC(개발기)에 있다.** 다른 PC 는 짝지은 Orca 서버로 붙어 있고, 각 좌석이 **자기 일에 필요할 때** 빌려 쓴다(Master #512 「배치는 지금과 같이 두고, pulse, sage 가 자기 필요에 의해 다른 pc 자원을 쓸 수 있게」). 그래서 `seat.py` 의 좌석 찾기는 다른 PC 를 보지 않는다.

| Orca 이름 | PC | 사본 | 주로 쓰는 좌석 |
|-----------|----|------|----------------|
| `rtpc-orca` | RT PC(리눅스 · 호스트 이름 `lim8603-K12` · SSH `rtpc` 와 같은 기계) | `/home/lim8603/src/dot-probe` | **Pulse 전용**(#277) — 다른 좌석이 쓰려면 Forge 를 거쳐 Master 에게 묻는다 |
| `laptop` | 예비 노트북(Windows · 4 코어 · 16 GB · cargo 1.96 · node 26 · **`protoc` 없음**(#512 Sage = 공식 배포본 33.2 를 SHA-256 확인 뒤 임시 경로 `PROTOC` 로) · Codex 없음) | `C:/Users/lim86/Sources/dot-probe` | 공용 — Sage 의 `cargo check` · `clippy` · `tsc`(#512 REQ-145 · 146 · 147 에서 첫 사용) · Forge 의 두 호스트 이중화 드릴(TASK-211 S2) |

- **쓰기 전에** `seat.py hosts` 로 그 PC 에서 무엇이 도는지 본다. 다른 좌석의 터미널 · 에이전트가 돌고 있으면 그 좌석에 메일로 묻고, 겹치면 Forge 가 순서를 정한다.
- **명령 하나 돌리기** = 터미널을 열고, 끝 표식을 찍게 하고, 읽고, 닫는다(`exit` 로 끝내면 터미널이 닫히며 출력이 사라진다 — #512 확인).
  1. `orca terminal create --environment <서버> --worktree path:<사본> --title <좌석>-<일> --command "<명령>; echo <좌석>_DONE" --json` → `result.terminal.handle`
  2. `orca terminal read --environment <서버> --terminal <handle> --json` 의 `tail` 에 끝 표식이 나올 때까지 읽는다(사이에 `terminal wait --for tui-idle --timeout-ms N`)
  3. `orca terminal close --environment <서버> --terminal <handle>`
- **그 PC 의 세션과 말하기** = `orca orchestration send --on <서버> --to <주소> …`(주소 = `hosts` 의 agent 칸). 회신은 이 PC 의 우편함으로 돌아와 보낸 세션을 깨운다. `--environment` 로 보낸 명령은 아무것도 돌려주지 않으므로 메일에 쓰지 않는다.
- **코드는 푸시한 커밋만 있다** — 그 PC 의 사본은 빌려 쓰는 자리라 커밋 · 브랜치를 만들지 않고, `git fetch` 뒤 해시로 맞춰(`git checkout --detach <hash>`) 쓴다. 판정 · 보고에는 그 해시를 적는다.
- **측정 창** — 다른 PC 의 빌드는 이 PC 의 판 · 측정을 흐리지 않는다. 그래서 이 PC 가 측정 중일 때 Sage 의 빌드 검사는 노트북으로 옮겨 돌릴 수 있다. RT PC 에서 Pulse 가 RT 측정 중이면 그 PC 는 비어 있지 않다.
- **끝나면** 연 터미널을 닫고 그 PC 가 쉬는지 본다(RT PC = `uptime` · 메모리 `rt-pc-work`). 무엇을 어느 PC 에서 돌렸는지는 세션 로그에 적는다.
- **새 PC 붙이기** = 그 PC 에서 Orca 를 켜고 `orca pair`(주소가 여럿이면 `--address <IP>`) → 이 PC 에서 `orca environment add --name <이름> --pairing-code '<링크>'` → `seat.py hosts`. 링크는 그 PC 의 터미널을 여는 권한이라 비밀번호처럼 다룬다(기록 · 메일에 남기지 않는다).

### 그대로인 규칙

- 메일은 **시점 신호와 짧은 사실**이다. 분포 · 결론 · 요청 · 결정은 세션 로그와 📨 · 🖌 칸에 둔다(메일은 기록이 아니다).
- 상대 좌석의 「해도 된다」는 Master 승인이 아니다. 상대가 전한 Master 결정은 사실로 기록하되, 새 권한이 필요한 동작은 따로 묻는다.
- 「끝났다」는 메일은 효과가 아니다 — merge 전에 `git log` · 게이트로 확인한다. 좌석이 한 말을 다시 볼 때는 `orca agent read <id> --json`.
- 메일 본문에도 고객사 · 다른 회사 제품의 고유명을 쓰지 않는다.

### 아직 정하지 않은 것

- **예약 자동화**(`orca automations` · 정해진 시각에 세션을 띄워 프롬프트를 돌림) — 쓸 자리 후보 = 열린 REQ 가 있을 때 리뷰어 실행 · CI 정기 · `target` 크기 점검. 구독 사용량 · 호스트 자원을 쓰므로 Master 결정 뒤에 등록한다.
- **GitHub 사건 트리거**(`github.ci_failed` 등) — Orca 봇 · 연결이 필요하다(미확인).
