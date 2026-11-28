# Change Proposal

> 공유 영역 변경 제안 — 별도 클론에서 다른 회사 모델(Gemini · GPT)이 리뷰만 하는 좌석을 운영한다. 입력 · 출력 · 공유 자원 세 경계와 리뷰 전용 진입 문서를 정한다

---

| 항목 | 내용 |
| --- | --- |
| ID | `PROP-006` |
| 제안자 | Master 구상(2026-09-25) · AI(Opus 5.5, 데스크톱 논의 세션 · 세션 로그 없음) 정리 — Master 검토용 |
| 대상 파일 | 신규 리뷰 클론(예: `D:\GitHub\lim8603\dot-probe-review`), `.cowork/members/sage/`(`reviews/` 신설 · `profile.md`), `01_cowork_protocol/role_realization.md`(F-07 실행 기록), 리뷰 클론 전용 진입 문서 |
| 상태 | **Approved — 구축 완료** |
| 제안일 | 2026-09-25 |
| 처리일 | 2026-09-25 (#214) |
| 처리자 | Master(lim8603) |
| 사유 | Master 가 직접 구축(「현재 PROP-006 을 구축했어」). D3 · D5 는 구축 때 초안을 대체해 확정 · **#215 개정(Master)** — D3 출력 = 최종 자리에 직접 커밋 · D8 요청 큐와 자동 왕복 신설 |

---

## 제안 내용

### 배경

Master 구상: 저장소 클론을 하나 더 두고, 그 폴더는 **리뷰 전용 AI 세션**으로만 운영한다. 한쪽은 프로젝트를 진행하고, 다른 쪽은 동시에 **다른 모델(Gemini · GPT)** 이 리뷰만 한다.

### 판단: 채택 권고

- **F-07 원칙의 가장 강한 실현이다.** `role_realization.md` 는 검증 좌석을 「다른 모델 · 별도 컨텍스트」로 돌려야 오류가 탈상관된다고 적는다. 지금의 독립 검증(`analyst-opus`)은 같은 Claude 계열이라 맹점을 일부 공유한다. 다른 회사 모델은 탈상관을 최대로 끌어올린다.
- **#184 사고를 구조로 막는다.** Gemini 실험 세션이 같은 작업 트리에서 `.git/index` 를 0바이트로 만들고 미푸시 커밋을 남겼다. 클론을 분리하면 그런 간섭이 구조적으로 불가능해진다.
- **새 좌석이 아니라 Sage 좌석의 실운영이다.** Sage = 「Document & Code Reviewer」로 이미 정의되어 있다. 이번 구상은 좌석을 늘리는 것이 아니라 Sage 를 사람 대신 다른 회사 모델로 물성화하는 것이다.

성패는 아래 세 경계와 진입 문서에 달려 있다.

---

## 구체적 변경 사항

### D1. 좌석 (권고: Sage)

- **권고:** 새 member 를 만들지 않고 `members/sage/` 를 쓴다. `profile.md` 의 「LLM 매핑」에 실행 모델(Gemini · GPT)과 실행 위치(리뷰 클론)를 적는다.
- 대안: 모델별 좌석(예: `sage-gemini` · `sage-gpt`)을 나눈다 — 두 모델을 동시에 돌려 결과를 비교할 계획이 있을 때만.

### D2. 입력 — 리뷰 클론이 코드를 받는 경로

미푸시 커밋을 10/1 CI 리셋까지 쌓아 두는 정책이라 GitHub 경유로는 최신을 못 본다. **로컬 폴더를 remote 로** 잇는다(푸시 · CI 분 소모 없음).

```bash
git -C D:/GitHub/lim8603/dot-probe-review remote add main D:/GitHub/lim8603/dot-probe
git -C D:/GitHub/lim8603/dot-probe-review fetch main
```

- 리뷰 범위 = **지난 리뷰 지점 이후의 diff.** 리뷰 클론이 ref `review/last` 를 들고, 리뷰를 마칠 때 리뷰한 커밋으로 옮긴다.
- 리뷰 클론은 코드를 고치지 않는다 — `sage/reviews` 브랜치는 보고서 커밋 전용이다(D3). 기본 범위의 기준점은 `review.py finish --advance` 가 옮긴다(#215). **#223 개정(Master 「제안대로」)** — 요청 방식에서는 「기본 범위 전체를 봤을 때만 옮긴다」가 채워지지 않아 기준점이 `2676e1d8` 에 멈춘 채 기본 범위가 278 커밋으로 쌓였다. 기준점은 주 세션이 요청서 `기준점` 칸으로 정하고, 그 요청을 닫는 회차가 `--advance <커밋>` 으로 옮긴다(`requests/README.md`).

### D3. 출력 — 결과가 돌아오는 경로 (#215 개정 · 구축 때의 `_reviews/` 복사 방식 대체)

- 리뷰 AI 는 보고서를 **최종 자리에 직접** 새 파일로 쓴다: `.cowork/members/sage/reviews/review_YYYY-MM-DD_NNN.md`. 그 밖의 추적 파일은 하나도 고치지 않는다.
- 회차마다 `sage/reviews` 브랜치를 `main/develop` 에서 **새로** 만들고(`review.py sync`), 마칠 때 그 새 파일 하나만 커밋한다(`review.py finish`). 커밋 작성자 = `Sage (<모델>)` — **누가 리뷰했는지가 git log 에 남는다.**
- 주 세션은 리뷰 클론 폴더에서 `fetch` 해 새 보고서 커밋만 `cherry-pick` 한다(`review.py pull`). 작성자가 보존된다.
- 구축 때 이 방식을 버린 이유(rebase 충돌)는 사라졌다: 브랜치를 회차마다 새로 만들고, 새 파일만 더하며, 「처리」 절은 주 세션만 쓴다 — **같은 파일을 두 쪽이 고치지 않는다.** `sync` 는 주 세션이 아직 가져가지 않은 보고서가 있으면 멈춘다(유실 방지).
- **정정 (#235 Master 「동일한 보고서 수정 정도는 할 수 있게」)** — 보고서는 주 세션이 「처리」 절을 쓰기 전까지 리뷰 쪽이 고칠 수 있다(`finish` 가 「revise」 커밋을 만든다). 주 세션이 이미 가져간 보고서라도 처리 전이면 `pull` 이 정정 커밋을 가져온다. 이때 `finish` 가 만든 `docs(sage):` 커밋만 고르고, 이미 가져간 것은 `git cherry` 로 거른다. 손으로 만든 되돌림 커밋은 가져오지 않는다. 처리 뒤에는 `finish` 가 거부하므로 두 쪽이 같은 파일을 동시에 고치는 일은 여전히 없다. `sync` 는 가져가지 않은 정정이 있어도 멈춘다.
- 주 세션은 발견 사항을 **검증한 뒤** 고친다(읽기 전용 판정 → 실결함만 테스트 먼저 실패 확인 → 수정 · 정책만 Master 에게). 다른 모델의 오탐이 Master 판단 부담으로 번지지 않게 한다.
- 처리 결과(수정 · 기각 · Master 안건)는 보고서의 「처리」 절에 `> 처리 = 주 세션 #NNN …` 줄로 시작해 적는다(이 줄이 「처리됨」 표지다). 리뷰 AI 는 다음 `sync` 로 그것을 받아 읽고 기각된 지적을 되풀이하지 않는다.

### D4. 공유 자원 — 동시에 돌 때 충돌하는 곳

| 자원 | 충돌 | 규칙 |
| --- | --- | --- |
| 테스트 DB `probe_solution_test` | 두 클론의 통합 테스트가 경합 | 리뷰 클론은 DB 테스트를 돌리지 않는다. 꼭 필요하면 DB 이름을 따로(`probe_solution_review`) |
| 포트 8080 · 8081 · 21061 등 | e2e 서버가 겹친다 | 리뷰 클론은 e2e 를 돌리지 않는다 |
| 디스크 `target/` | 두 번째 `target/` 이 생긴다(주 클론도 100 GB 초과 시 정리 대상) | 리뷰는 **읽기 중심**. 빌드는 `cargo check` · `cargo clippy` 까지 |
| 도커 컨테이너 | 같은 compose 프로젝트 이름이면 서로 내린다 | 리뷰 클론은 컨테이너를 올리지 않는다 |

### D5. 리뷰 전용 진입 문서 (필수 · 2026-09-25 구축 때 확정)

지금의 `GEMINI.md` · `AGENTS.md` 는 **주 개발 세션용 계약**이다(세션 로그 생성 · `project_state` 갱신 · 커밋 판단 위임). 리뷰 클론에서 그대로 읽히면 리뷰 AI 가 상태 문서를 고치기 시작한다.

추적 파일을 덮어쓰지 않는다(덮어쓰고 `skip-worktree` 로 숨기면 최신화 때마다 충돌한다). 대신 두 도구가 **git 제외 파일**을 읽게 한다.

| 도구 | 장치 | 리뷰 클론의 파일 |
| --- | --- | --- |
| 계약 본문 | — | `REVIEWER.md` |
| Codex(GPT) | 같은 위치의 `AGENTS.override.md` 가 `AGENTS.md` 를 대신한다 | `AGENTS.override.md` = `REVIEWER.md` 사본 |
| Gemini CLI | 프로젝트 `.gemini/settings.json` 의 `context.fileName` 이 `GEMINI.md` 를 대신한다 | `{"context": {"fileName": ["REVIEWER.md"]}}` |

- 셋 모두 리뷰 클론의 `.git/info/exclude` 에 등재했다(`REVIEWER.md` · `AGENTS.override.md` · `.gemini/` — `_reviews/` 는 #215 에 쓰임이 없어졌다).
- 계약을 고칠 때는 `REVIEWER.md` 를 고치고 `AGENTS.override.md` 로 다시 복사한다.
- 계약 요지(#215): git 은 스크립트로만(`review.py sync` · `finish`) · 쓰는 곳 = 새 보고서 파일 하나 · 푸시 금지 · DB 테스트 · e2e · 도커 금지(빌드는 `cargo check` · `clippy` · `tsc` · `eslint` 까지) · 범위 우선순위 = Master 직접 지시 > 열린 요청 > 기본 범위 · 보고서 머리에 실제로 본 범위 · 지난 리뷰와 처리 읽기 · 규칙 원천 읽기 · 반증 기본값 · 지적마다 `파일:줄` · 재현 조건 · 심각도 · 확신도 · **DB 상태 · 순서가 얽힌 지적 = 재현 테스트 초안(주 세션이 돌려 판정 — #231 PROP-008 기각의 대안)** · 라이브러리 동작은 설치 소스 인용 · 「확인했지만 문제없던 것」 절 · `--advance` 는 기본 범위를 다 봤을 때만 · 채팅 요약은 보고서에서 옮긴다.

### D6. 다른 회사 모델로 코드를 보내는 것

- Probe 는 개인 사전 보유 IP 로 관리한다. 쓰는 서비스마다 **입력의 학습 활용을 꺼 두었는지** 운영 시작 전에 확인한다.
- 리뷰 클론에 비밀 재료(인증서 · `.env` · OTA 개인키)가 없는지 확인한다 — 클론은 추적 파일만 가져오지만, 수동 복사를 하지 않는다.

### D7. 운영 리듬 (권고)

- 파일럿: 슬라이스 하나 또는 TASK 하나가 끝날 때마다 리뷰 1회. 발견의 실결함 비율 · 오탐 비율을 첫 3회 동안 적는다.
- 3회 뒤 판정: 실결함을 잡아 오면 상시 운영, 오탐만 늘면 렌즈를 좁히거나 중단. 판정 결과는 `retrospective.md` §4 Framework Back-Port Queue 로 올려 dot-cowork 프레임워크의 F-07 실행 예시 후보로 삼는다.

### D8. 요청 큐와 자동 왕복 (#215 신설 · Master 「물 흐르듯 협업」)

```mermaid
sequenceDiagram
    participant M as 주 세션 · Master
    participant D as 주 클론 develop
    participant R as 리뷰 클론 sage/reviews
    participant S as 리뷰 세션 (다른 회사 모델)
    M->>D: 요청 REQ-NNN 커밋 (선택)
    S->>R: review.py sync — fetch main · 브랜치 새로 · 열린 요청 · 파일 이름
    S->>R: 보고서 새 파일 작성 → review.py finish (작성자 Sage(모델))
    M->>D: review.py pull (세션 시작 훅) — 새 보고서 cherry-pick
    M->>D: 지적 검증 → 실결함 수정 → 「처리」 절 커밋
    S->>R: 다음 sync 가 처리 결과까지 받아 온다
```

- **요청** = `.cowork/members/sage/requests/REQ-NNN_<요약>.md`(서식 = 그 폴더 `README.md`). 주 클론만 쓰고, 상태 칸이 없다 — 보고서 하나가 `REQ-NNN` 을 적으면 닫힌다.
- **범위 우선순위** = Master 가 리뷰 세션에서 직접 준 지시 > 열린 요청 > 기본 범위 `refs/review/last..main/develop`.
- **도구** = `.cowork/tools/review.py`(주 클론에 추적 · 리뷰 클론은 `sync` 로 같은 판을 받는다). `sync` · `finish` = 리뷰 클론 · `pull` = 주 클론. 리뷰 클론 경로 = 주 클론 옆 `dot-probe-review`(환경 변수 `PROBE_REVIEW_CLONE` 로 바꾼다).
- **자동화** — 주 클론: Claude Code SessionStart 훅이 `pull` 을 돌려 새 보고서와 미처리 보고서를 세션 맥락에 올린다(훅 등록 = Master · `.claude/settings.json`). 다른 도구로 주 개발을 할 때는 세션 시작에 같은 명령을 손으로. 리뷰 클론: 계약의 첫 단계가 `sync` 다(도구에 시작 훅이 생기면 거기에 건다).

### 구축 기록 (2026-09-25 · 데스크톱 세션)

| 항목 | 상태 |
| --- | --- |
| 리뷰 클론 | `D:\GitHub\lim8603\dot-probe-review` — 주 클론에서 로컬 복제(`git clone -o main`), 약 44 MB · GitHub remote 없음 |
| 푸시 차단 | `main` remote 의 push URL = `DISABLED-review-clone-never-pushes` |
| 진입 문서 | `REVIEWER.md` · `AGENTS.override.md` · `.gemini/settings.json` (D5) |
| 출력 폴더 | ~~`_reviews/` (git 제외)~~ → #215: `.cowork/members/sage/reviews/` 직접 커밋(D3) |
| 첫 리뷰 시작점 | `refs/review/last` = `2676e1d8` — 다음 커밋부터 PROP-003 보안 수정 3건(`1ca6b23d` · `e079cdd8` · `f90df505`)이 들어 있어, 파일럿 1회차가 의도가 분명한 보안 수정을 포함한다. 범위 17커밋 |
| 주 클론 쪽 | 변경 없음. `members/sage/reviews/` 는 첫 리뷰를 가져올 때 만든다 · Sage `profile.md` 의 LLM 매핑은 D1 승인 때 적는다 |

---

## 처리 결과

<!-- Master 권한자가 처리 후 기록 -->

- **승인 · 구축 (2026-09-25 · Master)** — 구축은 데스크톱 세션이 했고, 주 세션(#214)은 읽기로만 확인했다: 리뷰 클론 `main` remote = 주 클론 폴더(push URL 차단) · 작업 트리 깨끗 · `.git/info/exclude` 넷 · `.gemini/settings.json` → `REVIEWER.md` · `AGENTS.override.md` = `REVIEWER.md` 사본(바이트 동일) · `refs/review/last` = `2676e1d8` · `main/develop` = `e09367c5`(첫 회차 범위 17커밋 · 50 파일) · 주 클론 remote 변경 없음.
- **남은 것** — D1 Sage `profile.md` 의 LLM 매핑(실행 모델)은 첫 회차를 돌린 모델로 적는다 · D6 서비스별 학습 활용 끄기 확인은 Master 몫 · D7 파일럿 3회 동안 실결함 · 오탐 비율 기록.
- **반입 절차(주 세션)** — `_reviews/review_*.md` 를 `.cowork/members/sage/reviews/` 로 복사 → 지적마다 읽기 전용 판정 → 실결함만 테스트 먼저 실패 확인 후 수정 → 「처리」 절 기록 → 커밋 → 리뷰 클론 `_reviews/` 원본 삭제.
- **1회차 반입 · 처리 (#215)** — Gemini Antigravity 가 Master 지시로 `client/src` 전반을 보고 `sage/reviews` 브랜치에 커밋해 두었다(구축 계약 밖이었지만 Master 가 이쪽이 맞다고 판단 → D3 개정). 주 세션이 검증: 실결함 5 · 오탐 3 → 수정 5커밋 · 처리 = 보고서 「처리」 절. 커밋 뒤 리뷰 클론 작업 트리의 보고서가 0바이트로 비어 있었다(커밋본은 멀쩡) → 계약이 git 을 스크립트로만 다루게 바꾼 이유.
- **개정 · 구축 (#215 · Master 「제안한 절차로 진행할 수 있게 양쪽 프로젝트 폴더 수정하자」)** — D3 개정 · D8 신설 · `review.py` · `requests/` · 리뷰 클론 `REVIEWER.md` · `AGENTS.override.md` 갱신 · Sage `profile.md` LLM 매핑(D1 해소). 임시 클론 두 개로 왕복 시험(추적 파일 수정 거부 · 커밋 작성자 · 미반입 보고서가 있으면 sync 정지 · pull 두 번째는 무동작 · 주 클론이 앞서 나간 뒤 cherry-pick · 요청 열림 → 닫힘) 통과. 리뷰 클론은 `sync` 로 새 절차 시작 상태(`refs/review/last` = `2676e1d8` 유지 — 서버 쪽 PROP-003 보안 수정이 아직 리뷰 전이다).
- **개정 (#511 · Master 「오르카 cli 로 독립 리뷰 세션들과도 통신 … 프로세스화」)** — 요청과 회신이 Orca 메일로 오간다: 주 세션은 REQ 를 커밋한 뒤 `seat.py wake sage --type dispatch`(세션이 없으면 Master 가 고른 모델을 `--agent` 로만 띄움 · 측정 창에는 깨우지 않음) · 리뷰 쪽은 `finish` 뒤 받은 메일에 `orchestration reply`(메일 없이 시작했으면 `seat.py send forge`) · 본문 파일은 리뷰 클론 밖. `review.py pull` 반입은 그대로. 리뷰 클론 `REVIEWER.md` 「마칠 때」 3 · 4 갱신 · `AGENTS.override.md` 다시 복사(바이트 동일). 공통 계약 = `tooling_environment_guide.md` §6.
