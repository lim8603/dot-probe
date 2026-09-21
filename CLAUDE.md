# [프로젝트명] — CLAUDE.md

이 프로젝트는 **AI-Human Cowork 프레임워크** 기반으로 Claude Code와 함께 개발된다.
이 파일은 Claude Code가 세션 시작 시 참조하는 **프로젝트 컨텍스트 파일**이다.

---

## 세션 시작 시 (Session Start Checklist)

1. 이 파일(`CLAUDE.md`)을 읽고 프로젝트 컨텍스트와 협업 규칙을 파악한다.
2. `.cowork/cowork.md`를 읽고 전체 산출물 체계와 협업 원칙을 확인한다. **(첫 세션에서 1회 숙지 — 이미 파악했으면 생략)**
3. `.cowork/01_cowork_protocol/document_role_inventory.md`를 읽고 협업 문서가 Governance / Canonical / Registry / Instance / Template / Log 중 무엇인지 구분한다. **(첫 세션에서 1회 숙지 — 이미 파악했으면 생략)**
4. `.cowork/06_evolution/project_state.md`를 읽고 현재 Phase, 활성 Intent, 활성 Milestone, 다음 시작점을 확인한다. `project_state.md` 안의 **Context Loading Guide** 섹션에 따라 현재 Phase에 필요한 registry/canonical 문서를 우선 로드한다.
5. 대화 언어, 작업 문서 언어, export 문서 언어를 확인한다.
6. `.cowork/members/<이름>/workspace/session_logs/` 아래 최신 개인 세션 로그를 확인하여 이전 맥락을 복원한다.
7. 필요 시 `.cowork/06_evolution/imported_context/`를 확인하되, 원문을 직접 기준 문서로 사용하지 않고 필요한 사실만 추출해 반영한다.
8. `.cowork/members/`에 현재 사용자 폴더가 없으면 이름을 확인해 프로필과 `workspace/` 구조를 생성한다. 팀 프로젝트면 역할/담당 영역을 묻고, 1인 프로젝트면 solo default를 적용한다.
9. `.cowork/members/*/proposals/`에 Pending 상태 Proposal이 있으면 Master 권한자에게 알린다.
10. 사용 가능한 키워드 목록을 간략히 공지한다: `마무리`, `~로 가자`, `제안`, `~단계로 넘어가자`, `릴리즈`.
11. 프로젝트 현황과 활성 Intent / Milestone, 활성 Task 목록을 **브리핑으로 먼저 출력**한다. (§1D)
12. Human의 응답(또는 최초 발화)을 브리핑 내용과 매칭하여 작업 모드를 판별한 뒤, **Plan → Approve → Execute** 사이클로 진행한다. (§1D)

---

## 핵심 규칙

- 의사결정 권한은 `.cowork/01_cowork_protocol/decision_authority_matrix.md`를 따른다.
- 문서 역할 구분과 기본 운영 방식은 `.cowork/01_cowork_protocol/document_role_inventory.md`를 기준으로 해석한다.
- 주요 설계 결정은 ADR로 기록한다 (`03_design_artifacts/adrs/ADR-NNN_[요약].md`).
- 세션 로딩은 registry/canonical 우선, template/log/archive는 필요 시만 참조한다.
- 문서 구조 변경과 Registry 승격은 Human 승인 후 진행한다.
- 불확실하면 추측하지 말고 질문한다.
- 대화 언어는 세션 시작 시 확인 (이 템플릿 기본: **한국어**), 코드/커밋은 **영문**.
- 문서 표현 규칙은 `.cowork/01_cowork_protocol/communication_convention.md`를 따른다. 언어 정책, 톤, 시각화 기준은 해당 문서를 우선한다.
- 도구별 승인 방식, 진입점 동기화, 프레임워크 업그레이드 운영은 `.cowork/01_cowork_protocol/tooling_environment_guide.md`와 이 진입점 문서를 함께 따른다.
- Human의 최종 결정을 존중하며, AI의 우려 표명은 1회로 제한한다.
- 코딩 컨벤션은 `.cowork/04_implementation/coding_convention.md`를 따른다. **프런트엔드 화면 · 조각을 만들 때는 `.cowork/04_implementation/frontend_ux_conventions.md`(한 줄 규칙 39)를 먼저 대조한다.**

---

## 자동 기록 (Auto-Recording)

Claude Code는 다음 행동을 **별도 허락 없이 자동으로** 수행한다:

- **세션 시작 시** `.cowork/members/<이름>/workspace/session_logs/session_YYYY-MM-DD_NNN.md`를 생성한다.
- **세션 시작 시 (1회)** `.gitignore`에 세션 로그 제외 규칙이 없으면 자동 추가한다.
- **세션 시작 시** `target/` 가 100 GB 를 넘으면 브리핑에 적고 `cargo sweep --maxsize 60` 을 권고한다(#209 — deps 311 GB + incremental 296 GB 가 드라이브를 채웠다. `--time` 은 rust-analyzer 가 fingerprint 를 매번 갱신해 아무것도 못 걷는다 · `deploy/doctor.ps1` 이 같은 경고를 낸다).
- **주요 상태 변경 시** `.cowork/06_evolution/project_state.md`를 함께 갱신한다.
- **세션 종료 시** 개인 `my_state.md`의 담당 작업, 다음 시작점, 이월 항목, 참조 세션 로그를 동기화한다. 이때 `project_state.md`·`my_state.md`의 완료 서사는 **최근 3세션만 본문 유지**, 초과분은 `state_archive.md`로 원문 이관한다(재발방지 R1 — `project_state.md` §작성/유지 규칙).
- **주요 결정, 파일 변경, 승인/거부** 발생 시 세션 로그에 즉시 기록한다.
- Human이 **"마무리"** 선언 시 세션 로그를 자동 마감한다.

---

## 자동화 규칙 (Automation Rules)

| 트리거 | Claude Code 자동 동작 |
|--------|-----------------|
| 파일 생성/수정/삭제 | 세션 로그 변경 파일 섹션에 즉시 기록 |
| `~로 가자` / `~로 결정` | ADR 파일 자동 생성 |
| `제안` 키워드 | Change Proposal 파일 생성 |
| Execute 사이클 완료 | Phase Document Map 기준, 해당 소스 문서 자동 업데이트 (§12 Passive Extraction). registry 비고 셀은 **재개 핵심만** 갱신하고 상세 서사는 세션 로그에 둔다. **현재 작업에 맥락이 영향을 주는 Task는 셀이 커도 그대로 둔다**(churn 금지) — 비대 정리는 `tasks/TASK-*.md` 분리(진행 중) 또는 세션 로그 포인터(Done + 기간 경과·맥락 영향 소멸) (재발방지 R2 — `task_registry.md` §셀 비대 방지 규칙) |
| `~단계로 넘어가자` | Pre-Gate Harvest → `quality_gate.md` 기준 자동 점검 |
| `릴리즈` / `문서 생성` / `export` | Pre-Release Harvest → Gate 5 점검 → `deliverable_plan.md`의 활성 항목을 `export_spec.md` 규칙으로 `docs/`에 생성 |
| 외부 대화/메모 반입 | `imported_context/`에 원문 보관 후 필요한 사실만 registry/canonical 문서에 추출 반영 |
| 디자인 질의/회신 | **`design-context.md` 한 곳으로만** 주고받는다 (§디자인 소통 채널) |
| 설계 결정 발생 | ADR 파일 자동 생성 및 채번 |
| 기술적 인사이트 발견 | `knowledge_base.md`에 재사용 가능한 요약만 승격 기록 |
| Phase 전환 | `quality_gate.md` 충족 여부 자동 점검 |
| `마무리` 선언 | Session End Enrichment Check → **`python .cowork/tools/task_status_check.py`(registry 상태 칸 ↔ Task 문서 대조 · #208 에서 넷이 어긋나 있었다)** → 세션 로그 자동 마감 + `my_state.md` 동기화 + **완료 서사 하베스트**(`project_state.md`·`my_state.md` 최근 3세션 초과분 → `state_archive.md` 원문 이관, 재발방지 R1) |
| `업그레이드` 키워드 | `tooling_environment_guide.md` + `upgrade_manifest.md` 기준으로 프레임워크 갱신 |
| 컨텍스트 윈도우 포화 감지 | 맥락 유지 품질 저하 시 세션 전환 권고 → Enrichment Check → 새 세션 안내 |
| 푸시 | **§CI 실행 정책**에 따라 head 커밋에 `[skip ci]` 를 붙일지 판단한다 (기본 = 붙인다) |
| 컨텍스트 변경 | 이 파일(`CLAUDE.md`) 자동 업데이트 |

---

## CI 실행 정책 (#138 Master 재위임 — 판단은 AI 가 한다)

리포가 **비공개**라 CI 는 계정의 무료 Actions 분을 쓴다 — **GitHub Free 월 2,000분**
(시간 아님), 소모는 **Linux 1× · Windows 2× · macOS 10×**, **잡마다 분 단위 올림**.

**초과해도 요금은 없다** (Master #138) — 결제수단이 없으면 청구가 아니라 **실행 차단**이다.
그러니 걸린 것은 돈이 아니라 **가용성**이고, 판단 기준도 그쪽이다: *이걸 지금 태우면
정작 필요할 때(릴리즈·크로스OS 추적) 못 돌 수 있는가.*

**실측 (2026-08-05, 8월 1일~5일 · Actions 사용 지표 화면)** — 이 화면은 **실측 분**이고
청구는 배수 적용분이다. 둘을 섞으면 38% 와 102% 사이를 오간다:

| ci.yml OS | 실측 | 배수 | 청구 환산 | 청구 비중 |
|---|---:|---:|---:|---:|
| windows | 363 | 2× | 726 | 36% |
| linux | 271 | 1× | 271 | 13% |
| **macos** | **101** | **10×** | **1,010** | **50%** |
| security.yml (linux) | 24 | 1× | 24 | 1% |
| 합 | 759 | | **~2,031** | |

**macOS 는 벽시계로 13% 인데 청구의 절반이다** (#130 의 "macOS 51%" 기록은 이 환산값을
말한 것이었다 — 화면 숫자와 어긋나 보이는 이유). 줄일 자리를 찾는다면 **macOS 레그가
첫 후보**다: 5개 잡 중 하나를 빼는 것만으로 청구가 반이 된다.

**그리고 환산값이 맞았다** — 같은 날 계정이 차단됐다(위 ⚠). 화면의 759 를 보고 "38%
남았다"고 읽으면 안 된다. **판단은 배수 적용값(~2,031/2,000)으로 한다.**

**판단은 AI 몫이다** (#138 Master 위임 — #130 의 "무조건 스킵"은 종료).
**여유가 있을 때** 의미 있는 코드 변경은 돌린다. `[skip ci]` 는 **돌릴 이유가 없거나
돌릴 수 없을 때** 붙인다.

> ⚠ **2026-09-05 (Master 실측) — 9월 분이 벌써 바닥이다: 차감 1,683 / 2,000 · 잔여 317분(청구 환산).**
> 내역 = 299 + 484 + **900(macOS 실측 90분 × 10)**. #186 한 세션이 CI 를 **3회**(①·③+④·⑤ 슬라이스별 푸시) 태운 것이 대부분이다 —
> 메모리 [[consecutive-push-cancels-running-ci]] 가 "묶어서 푸시"를 말하는데 지키지 않았다. **9월 잔여 기간 규칙**: ① 코드 푸시도
> `[skip ci]` 기본 — 로컬 게이트(fmt·clippy·전 스위트·tsc·eslint·vitest·e2e)를 CI 대신으로 삼는다 ② 태우는 것은 **릴리즈·크로스 OS
> 위험(경로·개행·시간·프로세스)·`.github/` 변경**뿐, 그것도 세션 끝에 **한 번** ③ 태울 때는 Master 에게 잔여분과 예상 소모(풀런 ≈ 100~130분
> 환산, macOS 가 절반)를 먼저 말한다. 리셋(10/1) 뒤 첫 푸시는 마커 없이.
> **Master 결정(#186): 9월 풀런은 9/21 한 번 — `gh workflow run ci.yml --ref develop`(푸시 불필요). 그때까지 모든 푸시는 `[skip ci]`.**
> 9/21 실행 전 체크 = 그동안 쌓인 미검증 커밋 목록 + 크로스 OS 위험 변경(경로·개행·시간·프로세스) 유무를 브리핑에 적는다.

> ⚠ **2026-09-20 실측 — 풀런 한 번이 288 환산분이다(내 예상 100~130 의 두 배 이상).** 실행 `35489656291` 잡별 벽시계와
> 배수: macOS 12분 ×10 = **120** · **Windows 64분 ×2 = 128** · ubuntu 28 · solution-db 8 · client 2 · wasm 2.
> **위 8월 표(≈100~130)를 예상치로 쓰면 안 된다** — 그것은 러너가 따뜻하고 코드가 지금보다 적었을 때의 값이다.
> 그리고 **macOS 만 비싼 것이 아니게 됐다**: Windows 가 64분을 썼고 그중 11분은 **캐시 업로드**였다(실 게이트는 05:24 에 다
> 끝났다). 줄일 자리를 찾으면 ① macOS 레그 ② Windows 캐시 단계 순서다. 이 회차 뒤 **9월 잔여 ≈ 29 환산분**이므로,
> 리셋(10/1) 전까지 태울 수 있는 것은 **Linux 한 레그뿐이다.**
>
> **`gh run rerun --job <id>` 은 고친 코드를 검증하지 못한다** — 재실행은 그 실행이 가리키는 커밋으로 돈다. 잡 하나만
> 새 커밋으로 돌리고 싶으면 `ci.yml` 의 `workflow_dispatch` 에 잡 선택 입력을 달아야 한다(현재 입력 없음).

> 〔직전〕 ⚠ **2026-08-05 현재 소진 상태다 — 리셋 전까지 CI 는 없다.**
> 이날 07:38 푸시의 5개 잡이 전부 **4~13초 만에** 죽었고 annotation 이 이유를 적었다:
> *"The job was not started because recent account payments have failed or your
> spending limit needs to be increased."* 20분 전 `workflow_dispatch` 는 정상
> 실행됐으므로(WASM 통과) **그 실행이 마지막 여유를 썼다.**
> 그러니 지금 `[skip ci]` 를 붙이는 이유는 분을 아끼려는 게 아니라 — 아낄 분이 없다 —
> **실패한 red run 을 원장에 쌓지 않기 위해서다.** 리셋 후 첫 푸시는 마커 없이 태운다.

**돌린다** — 아래 중 하나라도:

1. **TASK·슬라이스 완료** · 연속 기능 작업의 마지막 푸시
2. **크로스 OS 위험** — 경로·구분자·시간·인코딩·개행·프로세스·파일시스템
   (#128 의 `sanitize_filename` 이 정확히 이 자리에서 2주를 숨었다)
3. **의존성·툴체인·워크플로 변경** — `Cargo.lock` · `rust-toolchain.toml` · `.github/`
4. **CI 가 아는 마지막 판정이 red 이거나 오래됐을 때** — 미확인 커밋이 쌓이면
   그 자체가 부채다. 푸시 없이 회수하려면 `gh workflow run ci.yml --ref develop`.
5. **AI 판단으로 검증이 필요할 때**

**스킵한다(`[skip ci]`)** — 아래 전부일 때:

- 문서·기록만 바꾼 푸시 — **마커는 늘 붙인다.** `paths-ignore` 는 `ci.yml` 에만 있고
  **`security.yml` 에는 없다**(#139 실측 — `.cowork/**` 만 바꾼 푸시에 Security 가 돌아
  9초 만에 죽었다). 즉 *"걸러 주면 마커가 불필요하다"* 는 **`ci.yml` 에만 참**이다
- 직전 코드 푸시가 이미 CI 를 통과했고 그 뒤로 코드가 안 바뀐 경우
- 잔여 분이 **바닥에 가까운데** 곧 릴리즈·크로스OS 검증이 예정된 경우

**푸시 후 `gh run list` 로 결론까지 확인한다** — #128 이 7월 18일부터 빨간불인 걸
2주간 못 본 이유가 정확히 이 확인의 부재다.

**주의 2건**

- `[skip ci]` 는 **head 커밋**만 본다. 코드 커밋 뒤에 문서 커밋을 얹어 푸시하면
  **그 문서 커밋의 마커가 앞의 코드까지 통째로 스킵시킨다.**
- `[skip ci]` 는 **그 푸시의 모든 워크플로**를 끈다(Security 포함). ADR-040 이 알람을
  야간 스케줄에 두고 push 실행은 보고로만 설계했기 때문에 성립한다.

**주의 3건**

- `[skip ci]` 는 **head 커밋**만 본다. 코드 커밋 뒤에 문서 커밋을 얹어 푸시하면
  **그 문서 커밋의 마커가 앞의 코드까지 통째로 스킵시킨다.**
- `[skip ci]` 는 **그 푸시의 모든 워크플로**를 끈다(Security 포함). ADR-040 이 알람을
  야간 스케줄에 두고 push 실행은 보고로만 설계했기 때문에 성립한다.
- **깜빡하면 CI 가 돈다.** 그 방향이 맞다 — 50분은 회수 가능하지만, 조용히 안 돈 검사는
  #128·#129·#130 이 연속으로 물린 함정이다.

⚠ **`paths-ignore` 를 믿고 마커를 빼지 마라 (#139 실측).** `**/*.md` · `.cowork/**` 는
**`ci.yml` 에만** 걸려 있고 **`security.yml` 에는 `paths-ignore` 자체가 없다** — 그래서
`.cowork/` 만 바꾼 푸시에도 Security 가 돈다. 소진 상태에서 그것은 **원장에 쌓이는
red run** 이다(#139 에서 실제로 하나 쌓였다). 〔후속 후보〕 `security.yml` 에도
`paths-ignore` 를 다는 것 — 단 `.github/` 변경은 CI 를 태워 확인해야 하는 부류라
**리셋 후에 한다.**

푸시 없이 검증만 하려면 `gh workflow run ci.yml --ref develop`.

---

## 디자인 소통 채널 (#138 · #176 재편 · #205 읽기 경로)

Claude Design 과의 질의·회신 **규약은 [`design-protocol.md`](design/design-protocol.md)
를 따른다**(디자인이 발급한 규약 문서 · 서식·공통 규칙의 SSOT). 창구는 **`design-context.md`
한 파일**이다. 시안(`*.dc.html`)·`support.js`·창구 3종(`design-context.md`·`design-protocol.md`·
`icon-map.md`)은 저장소 루트 **`design/`** 폴더에 모여 있다(#177 이전 — cowork 설계 문서와 분리).

- ⚠ **내장 `DesignSync` 도구는 이 환경에서 인증 불가**(GitHub `anthropics/claude-code` #75024 —
  데스크톱·웹·터미널 CLI 전 환경 미해결). `/design-login`·`/design-sync` 도 막힌다. 그래서 왕복은
  **파일로** 한다(#176 확립) — 창구는 그대로이고 #205 에 바뀐 것은 **회신을 나르는 수단**뿐이다(MCP 에는
  디자인에게 일을 시키는 도구가 없다):
  - **구현 → 디자인**: `design-context.md` 에 `## 🎨 새 요청` 블록을 커밋·푸시(커밋 메시지에
    *"디자인 요청 추가 — 동기화 필요"* 명시) → Master 가 디자인에 "동기화" → 디자인이 저장소를 읽는다.
  - **디자인 → 구현 (#205 · Master 승인)**: Master 가 "동기화" 한마디 → **구현이 캔버스 `outbox/` 를 직접 읽는다** —
    `mcp__claude_design__*`(지연 로드 · `ToolSearch select:` 로 스키마 먼저 · 「프로브」 = `84e1f033-ee53-409c-993d-cc364d666311`).
    ① `read_file outbox/urls.md` = **이번 판의 정본 표**(파일 · 제자리 · URL) ② 얹을 글(`*-append*.md` · `master-changes.md`)은
    `read_file` 본문을 엔티티 복원해 `design-context.md` 에 얹는다 ③ 시안은 **바이트 그대로** 들인다 — 큰 파일은 `read_file` 결과가 컨텍스트 한도를
    넘어 하네스 `tool-results/*.txt` 로 떨어지므로(96 KB 실측 · **40 KB 는 채팅으로 온다** #206) `python design/design_import.py unwrap <txt> <제자리> --size N`,
    채팅으로 온 파일은 **지난 판 로컬 사본과의 차이만** 스크립트 치환으로 적용하고(전부 새로 받아 적는 것은 최후) 어느 쪽이든 **캔버스 크기와 바이트 수가 같아야 쓴다**
    (URL 열은 #206 규약 §2 개정으로 없다 — `curl` · `strip` 경로는 은퇴)
    ④ **`--size` = `list_files` 가 말한 캔버스 크기** — 안 맞으면 쓰지 않는다 ⑤ 얹고 덮어쓴 뒤 **커밋**.
    **`outbox` 폴더는 저장소에 만들지 않는다 · 캔버스에는 쓰지 않는다**(쓰기 도구가 있어도 — 캔버스는 디자인 것이다).
    브리핑 때 `list_files` 의 etag(마이크로초 시각)를 마지막 반입 커밋 시각과 대조해 **미반입 변경**을 먼저 말한다 — `outbox/` 는 **이번 판만** 남는다(#206 부터 디자인이 지난 판을 비운다).
- **마스터 지시로 바뀐 시안**은 구현 요청의 답이 아니라 `design-protocol.md` §3 **「🧭 마스터 요청」** 서식으로
  `design-context.md` **맨 아래 새 항목**으로 온다(디자인 `outbox/master-changes.md` 누적본 · 붙여넣기 전용). 답할 항목이
  없으니 읽고 계약 요청만 골라내면 닫는다(#187).
- 아이콘 대응은 `icon-map.md` 가 SSOT — **표에 없는 이름을 추론하지 않는다.** 없으면 `design-context.md`
  에 물어서 표를 넓힌다. 계약 없는 칸 `*`·어휘·색만으로 뜻 금지(WCAG)·역할 4종 = `design-protocol.md` §6.
- 시안 사본(`*.dc.html`)은 **레퍼런스이지 고칠 대상이 아니다**(#135 Master 종결). 커스텀 런타임
  `support.js` 의존(`{{ }}`=값 바인딩·`<sc-if>`=조건 렌더). 시안이 틀렸으면 고치는 곳은 캔버스다.

---

## 키워드 요약

| 키워드 | 자동 동작 |
|--------|-----------|
| `마무리` / `끝` / `오늘 여기까지` | Enrichment Check → 세션 종료 처리 (요약, 이월 항목, 다음 컨텍스트) |
| `~로 가자` / `~로 결정` | ADR 자동 생성 |
| `제안` | Change Proposal 생성 |
| `~단계로 넘어가자` | Pre-Gate Harvest → Quality Gate 자동 점검 |
| `릴리즈` / `문서 생성` / `export` | Pre-Release Harvest → Gate 5 점검 → 활성화된 기본 추천 14종과 승인된 확장 산출물(15+) 생성 (`docs/`) |
| `업그레이드` | `tooling_environment_guide.md` + `upgrade_manifest.md` 기준으로 프레임워크 갱신 |

---

## 프로젝트 컨텍스트

> 아래 항목은 프로젝트 시작 시 채워야 하며, 변경 시 AI가 자동 업데이트한다.

- **프로젝트:** Probe — AMR 관제/로봇 제어 시스템 (Rust 통일, Plugin·Port 아키텍처, Simulation-First, AI-Human Cowork 프레임워크 기반)
- **기술 스택:** Rust stable + Cargo workspace · Tokio + Axum + tonic (gRPC) · rumqttd(내장)/rumqttc (VDA5050 3.0 over MQTT) · PostgreSQL 16 + TimescaleDB + Redis 7 + SQLite 3 + InfluxDB 2.x · React 19 + TypeScript 5 + Vite + MUI + ECharts + Redux Toolkit + MapLibre GL · rustls · OpenTelemetry + Prometheus (상세: `.cowork/03_design_artifacts/tech_stack.md`)
- **주 언어:** 대화/문서 한국어 · 코드/커밋 메시지 영문 · 백엔드 Rust · 프론트엔드 TypeScript · 프로토콜 Protobuf(tonic) / VDA5050 JSON
- **시각화 모드:** Mermaid (기본, `.cowork/01_cowork_protocol/communication_convention.md` §시각화 정책)
- **핵심 문서:** `.cowork/cowork.md` · `.cowork/01_cowork_protocol/document_role_inventory.md` · `.cowork/01_cowork_protocol/decision_authority_matrix.md` · `.cowork/01_cowork_protocol/communication_convention.md` · `.cowork/01_cowork_protocol/tooling_environment_guide.md` · `.cowork/06_evolution/project_state.md` · `.cowork/03_design_artifacts/tech_stack.md` · `.cowork/03_design_artifacts/adr_registry.md` · `.cowork/04_implementation/coding_convention.md` · `.cowork/04_implementation/frontend_ux_conventions.md`

---
