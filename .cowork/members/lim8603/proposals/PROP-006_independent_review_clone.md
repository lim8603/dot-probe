# Change Proposal

> 공유 영역 변경 제안 — 별도 클론에서 다른 회사 모델(Gemini · GPT)이 리뷰만 하는 좌석을 운영한다. 입력 · 출력 · 공유 자원 세 경계와 리뷰 전용 진입 문서를 정한다

---

| 항목 | 내용 |
| --- | --- |
| ID | `PROP-006` |
| 제안자 | Master 구상(2026-09-25) · AI(Opus 5.5, 데스크톱 논의 세션 · 세션 로그 없음) 정리 — Master 검토용 |
| 대상 파일 | 신규 리뷰 클론(예: `D:\GitHub\lim8603\dot-probe-review`), `.cowork/members/sage/`(`reviews/` 신설 · `profile.md`), `01_cowork_protocol/role_realization.md`(F-07 실행 기록), 리뷰 클론 전용 진입 문서 |
| 상태 | Pending |
| 제안일 | 2026-09-25 |
| 처리일 | |
| 처리자 | |
| 사유 | |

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
- 리뷰 클론은 `main/develop` 을 읽기만 한다 — 거기서 브랜치를 만들어 코드를 고치지 않는다.

### D3. 출력 — 결과가 돌아오는 경로

- 리뷰 AI 는 **코드 · 상태 문서 · 원장을 고치지 않는다.** 쓰는 곳은 `.cowork/members/sage/reviews/` 하나.
- 파일 이름: `review_YYYY-MM-DD_NNN.md`. 머리에 리뷰 범위(`review/last..<커밋>`) · 모델 · 렌즈를 적는다.
- 리뷰 클론은 로컬 브랜치 `sage/reviews` 에만 커밋한다.
- 주 클론은 반대 방향 remote 로 가져오고, **병합하지 않고 파일만 꺼낸다**(develop 에 리뷰 클론의 이력 · 병합 커밋이 섞이지 않게).

```bash
git -C D:/GitHub/lim8603/dot-probe remote add review D:/GitHub/lim8603/dot-probe-review
git -C D:/GitHub/lim8603/dot-probe fetch review
git -C D:/GitHub/lim8603/dot-probe checkout review/sage/reviews -- .cowork/members/sage/reviews/
```

- 주 세션은 발견 사항을 **검증한 뒤** 고친다(읽기 전용 판정 → 실결함만 테스트 먼저 실패 확인 → 수정 · 정책만 Master 에게). 다른 모델의 오탐이 Master 판단 부담으로 번지지 않게 한다.
- 처리 결과(수정 · 기각 · Master 안건)는 주 세션이 같은 리뷰 파일 아래 「처리」 절에 적는다 — 리뷰 클론은 다음 fetch 때 그것을 읽고 같은 지적을 되풀이하지 않는다.

### D4. 공유 자원 — 동시에 돌 때 충돌하는 곳

| 자원 | 충돌 | 규칙 |
| --- | --- | --- |
| 테스트 DB `probe_solution_test` | 두 클론의 통합 테스트가 경합 | 리뷰 클론은 DB 테스트를 돌리지 않는다. 꼭 필요하면 DB 이름을 따로(`probe_solution_review`) |
| 포트 8080 · 8081 · 21061 등 | e2e 서버가 겹친다 | 리뷰 클론은 e2e 를 돌리지 않는다 |
| 디스크 `target/` | 두 번째 `target/` 이 생긴다(주 클론도 100 GB 초과 시 정리 대상) | 리뷰는 **읽기 중심**. 빌드는 `cargo check` · `cargo clippy` 까지 |
| 도커 컨테이너 | 같은 compose 프로젝트 이름이면 서로 내린다 | 리뷰 클론은 컨테이너를 올리지 않는다 |

### D5. 리뷰 전용 진입 문서 (필수)

지금의 `GEMINI.md` · `AGENTS.md` 는 **주 개발 세션용 계약**이다(세션 로그 생성 · `project_state` 갱신 · 커밋 판단 위임). 리뷰 클론에서 그대로 읽히면 리뷰 AI 가 상태 문서를 고치기 시작한다.

- 리뷰 클론에서만 진입 파일을 아래 계약으로 **덮어쓴다**(주 클론의 파일은 그대로). 덮어쓴 파일은 리뷰 클론에서 `git update-index --skip-worktree` 로 커밋 대상에서 뺀다.
- 초안:

```markdown
# Probe — 리뷰 전용 좌석 (Sage)

이 클론은 리뷰 전용이다. 너는 Sage 좌석(Document & Code Reviewer)을 맡는다.

## 절대 규칙
- 코드 · `.cowork/` 의 상태 문서 · 원장(registry) · ADR 을 수정하지 않는다.
- 쓰는 곳은 `.cowork/members/sage/reviews/review_YYYY-MM-DD_NNN.md` 하나다.
- 커밋은 로컬 브랜치 `sage/reviews` 에만 한다. 푸시하지 않는다.
- DB 테스트 · e2e · 도커를 돌리지 않는다. 빌드는 `cargo check` · `cargo clippy` 까지.

## 시작 절차
1. `git fetch main` → 리뷰 범위 = `review/last..main/develop`.
2. `.cowork/members/sage/reviews/` 의 지난 리뷰와 그 「처리」 절을 읽는다 — 기각된 지적을 되풀이하지 않는다.
3. 규칙 원천을 읽는다: `CLAUDE.md` 「핵심 규칙」 · `.cowork/04_implementation/coding_convention.md` ·
   `frontend_ux_conventions.md` · `.claude/skills/code-comments/SKILL.md` · 관련 ADR.

## 행동 계약
- **반증을 기본값으로.** 「맞아 보인다」가 아니라 「틀린 곳을 찾는다」. 불확실하면 불확실하다고 적는다.
- 지적마다: 파일:줄 · 무엇이 틀렸나 · 재현 조건(입력 → 잘못된 결과) · 심각도 · 확신도.
- 「없다」를 grep 한 번으로 단정하지 않는다. 설계 결정을 결함으로 부르기 전에 ADR · 이월 표를 확인한다.
- 스타일 취향은 지적하지 않는다. 프로젝트 규칙 위반과 동작 결함만.

## 언어
- 리뷰 문서는 한국어. 코드 인용은 원문 그대로.
```

### D6. 다른 회사 모델로 코드를 보내는 것

- Probe 는 개인 사전 보유 IP 로 관리한다. 쓰는 서비스마다 **입력의 학습 활용을 꺼 두었는지** 운영 시작 전에 확인한다.
- 리뷰 클론에 비밀 재료(인증서 · `.env` · OTA 개인키)가 없는지 확인한다 — 클론은 추적 파일만 가져오지만, 수동 복사를 하지 않는다.

### D7. 운영 리듬 (권고)

- 파일럿: 슬라이스 하나 또는 TASK 하나가 끝날 때마다 리뷰 1회. 발견의 실결함 비율 · 오탐 비율을 첫 3회 동안 적는다.
- 3회 뒤 판정: 실결함을 잡아 오면 상시 운영, 오탐만 늘면 렌즈를 좁히거나 중단. 판정 결과는 `retrospective.md` §4 Framework Back-Port Queue 로 올려 dot-cowork 프레임워크의 F-07 실행 예시 후보로 삼는다.

---

## 처리 결과

<!-- Master 권한자가 처리 후 기록 -->
