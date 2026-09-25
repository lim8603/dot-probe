# TASK-190 — 전체 소스코드 주석 정리 (추석 특별 ②)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#214) — S0~S5 Done** — 저장소 전체(백엔드 + client/src · e2e · client 루트 설정) 주석 한글 · 추적 흔적 0 · rustdoc 경고 0 · 다음 = **S6 i18n 5곳** → S7 |
| 담당 | Forge + Lux + Sage |
| Milestone | 횡단(MS-005 · MS-007 · MS-008) |
| Intent | — |
| 유래 | Master #211 「전체 소스코드 주석 정리」 · #213 목표 · 규칙 지시 · `06_evolution/code_comment_growth_2026-08-11.md`(29,545줄 회고) |

## 목표 (Master #213)

1. **형식** — Rust 는 rustdoc(`///` · `//!`), TypeScript/JavaScript 는 TSDoc/JSDoc(`/** */`). TS 는 타입이 시그니처에 있으므로 `@param {string}` 같은 타입 표기는 쓰지 않는다 — 설명 · `@example` · `@deprecated` 위주.
2. **내용** — 클래스 · 함수 · 파라미터의 **목적과 사유**(코드만 봐서는 모르는 맥락)를 먼저 남긴다.
3. **언어** — 주석은 **영문만**, 간결하게. 논의 원문을 옮겨 둔 주석 · 한영 혼용을 걷는다.
4. **자리** — 설명은 클래스 · 함수 머리에 모은다. 본문 안에는 단락 구분 · 수식 설명 · 어려운 조건 설명만 남기고, 나머지는 지우거나 머리 주석으로 옮긴다.
5. **정돈** — 주석을 지워 생긴 빈 줄 · 어색한 배치는 소스까지 함께 정리한다.
6. **i18n** — 사람이 읽는 화면 문구가 코드에 한국어로 박힌 곳을 다국어로 옮긴다.

## 규칙 — 정본 = 스킬 [`.claude/skills/code-comments/SKILL.md`](../../../.claude/skills/code-comments/SKILL.md) (#213)

> 아래 표는 계획 당시의 정리다. 규칙을 고칠 때는 **스킬을 고친다** — `coding_convention.md` §주석 규칙 · 네 진입점은 스킬을 가리킨다.

### 남긴다 (간결하게)

| 종류 | 예 |
|---|---|
| 선언 머리의 문서 주석 | 공개 · 모듈 경계의 타입 · 함수 · 트레이트 · 컴포넌트 · 훅. 첫 줄은 한 문장 요약 |
| 목적 · 사유 · 불변조건 · 단위 | 「왜 이 모양인가」 · 「무엇이 늘 참인가」 · mm / ms / rad |
| 알고리즘 · 수식 · 특별 상수 | 공식 · 좌표계 · 매직 넘버의 출처 |
| 어려운 코드 · 약어 풀이 · 어려운 조건문 | `ku/ki/kd` · 순서가 중요한 분기 |
| 단락 구분 | 긴 함수 안의 한 줄 머리 |
| 함정 · 안전 | `// SAFETY:` · `#[allow]` 직전 RATIONALE · 동시성 · 순서 함정 |
| 설계 근거 포인터 | **한 줄로만** `See ADR-066.` — ADR 은 `docs/` 로 정제된다 |
| 중요하다고 판단한 주석 | 반드시 있어야 할 계약 · 함정은 길어도 된다 |

### 걷는다

| 종류 | 예 |
|---|---|
| 프로세스 추적 흔적 | `TASK-013(b-1)` · `#153` · `MS-007` · `S2` · `B63` · `D10` · `Amendment` 경위 · `Master` 인용 |
| 코드 설명이 아닌 서사 | 결정 경위 · 의견 · 「이전에는 ~였다」 회고 · 은퇴한 설계 참조 |
| 코드를 되풀이하는 설명 | `// increment i` 류 |
| 타입 중복 JSDoc | `@param {string} name` 의 `{string}` |
| 고객사 · 다른 회사 제품의 고유명 | `no-customer-names` 규칙 |

### 기능 추가가 남긴 치우침

기능을 덧붙이며 **추가한 부분에만 주석이 생긴 자리**(같은 파일의 옛 부분은 무주석)를 찾아, 파일 전체가 같은 밀도가 되게 맞춘다 — 추가분 주석은 줄이고, 머리 주석이 없는 핵심 선언에는 한 줄을 채운다.

### 용어

한국어 도메인 용어는 [`domain_glossary.md`](../../02_project_definition/domain_glossary.md) 의 영문 열로 옮긴다(운반물 = payload · 설비 = equipment · 작업양식 = job template · 규약 = protocol · 주문 = order · 임무 = mission …). 코드 식별자와 같은 낱말을 쓴다.

## 실측 (#213 · 2026-09-24 · `git ls-files` 기준 742 파일)

| 묶음 | 파일 | 주석 줄 | 한글 주석 줄 | 추적 흔적 줄 | ADR 줄 |
|---|---|---|---|---|---|
| core (11 크레이트) | 105 | 7,372 | 450 | 204 | 103 |
| ports (12 크레이트) | 84 | 5,457 | 78 | 178 | 119 |
| plugins (adapters · devices · strategies) | 37 | 2,731 | 21 | 109 | 89 |
| proto (`.proto` 원본) | 11 | 546 | 213 | 42 | 39 |
| servers/agent · robot · order-sim | 30 | 2,723 | 1,482 | 131 | 97 |
| servers/fleet | 38 | 5,146 | 315 | 426 | 326 |
| servers/solution | 171 | 8,134 | 2,281 | 741 | 568 |
| client/src | 226 | 6,526 | 5,023 | 607 | 312 |
| client/e2e | 28 | 1,515 | 1,266 | 216 | 72 |
| deploy (ps1 · yml) | 6 | 315 | 113 | 24 | 18 |
| **대상 합계** | **736** | **40,465** | **11,242** | **2,678** | **1,743** |
| (제외) client 생성물 · 루트 설정 | 6 | 2,127 | 247 | 103 | 102 |

- 형식 분포: 문서 주석 25,794 · 줄 주석 9,478 · 행 끝 주석 363. TS 의 `@param {type}` = **0**(이미 없다).
- 사람이 읽는 한국어 하드코딩(주석 · 테스트 제외): **client 5곳**(미니맵 라벨 셋 · 포트 「단」 · 기본 시나리오 이름) · **서버 약 110줄**(승격 게이트 판정 문구 `gate_checks.rs` · `gate_geometry.rs` · `solutions.rs` · 설비 종류 스키마 제목 `equipment_kinds.rs` · 로봇 모델 전원 선택지 · Fleet 가 짓는 임무 이름 · 오버레이 검증 라벨 · order-sim 안내문 · OpenAPI `description = "…"` 속성).
- 테스트의 한국어: Rust 단언 메시지 약 240줄 · e2e 테스트 이름 100개. e2e 의 **화면 문구 선택자**(`getByText('저장')`)는 한국어 로캘을 검사하는 것이라 대상이 아니다.
- 기존 표식: `SAFETY:` 42 · `#[allow(` 192 · `TODO(TASK-…)` 3 · TODO/FIXME 전체 8.

## 계획안에서 채운 것 (Master 목록에 없던 것)

| # | 무엇 | 왜 |
|---|---|---|
| G1 | **마이그레이션 SQL 은 한 글자도 건드리지 않는다** | `sqlx::migrate!` 가 파일 체크섬을 기록한다 — 적용된 마이그레이션의 주석만 바꿔도 기존 DB 가 「이미 적용된 마이그레이션이 바뀌었다」로 기동을 거부한다 |
| G2 | **Rust 문서 주석 = OpenAPI 설명** | utoipa 가 DTO · 핸들러의 `///` 와 `description = "…"` 를 `openapi.json` 으로 옮긴다(지금 한국어 설명이 API 문서에 실려 있다). 서버 슬라이스마다 `openapi.json` 재생성 + `npm run gen:api` · 커밋본 일치 테스트가 강제 |
| G3 | **동작 불변 증명 = 주석만 바뀌었다는 기계 검사** | 수만 줄을 눈으로 확인할 수 없다. `.cowork/tools/comment_only_diff.py`(신설) — 전후 파일을 어휘 분석해 주석 · 공백을 뺀 토큰열이 같으면 통과, 문자열 리터럴만 바뀌면 목록으로 보고(테스트 메시지 · OpenAPI 설명), 코드 토큰이 바뀌면 실패. i18n 은 동작 변경이라 이 검사 밖의 별도 커밋 |
| G4 | **doctest** | rustdoc 의 코드 블록은 테스트다 — 문서 주석을 고치면 `cargo test --doc` 이 게이트에 든다 · `cargo doc` 깨진 링크 0(`-D rustdoc::broken_intra_doc_links`) |
| G5 | **재발 방지** | 정리해도 다음 세션이 `#214` · `TASK-192` 를 다시 적으면 되돌아간다. ① 검사기 `.cowork/tools/comment_lint.py`(주석 안의 한글 · 추적 흔적을 잡는다 · 로컬 게이트에 한 줄) ② 네 진입점(`CLAUDE.md` · `AGENTS.md` · `GEMINI.md` · `copilot-instructions.md`) 핵심 규칙에 한 줄 「주석은 영문 · 추적 흔적 금지」 |
| G6 | **빈 줄 정돈의 기계 보장** | Rust = `rustfmt` 가 연속 빈 줄을 하나로 접는다(기본값). TS = 규칙이 없다 → `eslint` 에 `no-multiple-empty-lines: [error, { max: 1 }]` 추가 |
| G7 | **TODO 표기** | 현 규약 「`TODO(TASK-xxx):`」가 추적 흔적 금지와 부딪친다 → `TODO:` + 영문 한 줄로 바꾸고 추적은 백로그가 든다(대상 3건) |
| G8 | **테스트의 개발자용 문자열도 영문** (Master 승인 #213) | 테스트 이름 · 단언 메시지는 주석과 같은 독자(개발자)다 → 영문. 화면 문구 선택자는 그대로 |
| G9 | **생성물 · 서드파티 제외** | `proto/probe-proto` 생성 코드 · `client/src/api/generated*.ts`(G2 로 재생성될 뿐) · `.cowork/` · `design/` · `docs/` |
| G10 | **보정용 파일럿** | 규칙 표만으로는 「얼마나 줄이나」의 감이 에이전트마다 갈린다. 작은 크레이트 하나 + 클라 폴더 하나를 먼저 정리해 Master 가 diff 를 보고 밀도를 정한 뒤, 그 결과를 전 슬라이스의 **예시**로 붙인다 |

## 슬라이스 (범위 · 방법)

| # | 범위 | 방법 | 게이트 |
|---|---|---|---|
| **S0** | 규칙 · 도구 · 파일럿 | ✅ 규칙 = 스킬 `code-comments`(`5f351159` · 파일럿 뒤 확인 둘 추가 `bdf5e4cd`) · ✅ G3 `comment_only_diff.py` · G5 `comment_lint.py`(기준선 한글 10,377 · 추적 1,984) · G6 eslint 빈 줄(`1ebca917`) · ✅ 파일럿 = `core/probe-tls`(한글 195줄이 있어 `probe-math` 대신 · `badcc31b`) + `client/src/components/master`(`879dd47a`) — 주석 줄 275 → 249 · 420 → 384(각 -10%) · 사실과 다른 주석 둘 · 엉뚱한 선언에 붙은 문서 주석 하나를 고침 · **Master 밀도 확정 대기** | 파일럿 diff Master 승인 |
| **S1** | `core/*` 11 · `ports/*` 12 | ✅ **Done (#213)** — analyst-opus 다섯 병렬(약 120만 토큰) · 커밋 `85c257f7` · `631c5a11` · `c7865634` · `3963ca69` · `93794bb6` · `a1275925` · `d8874bf7` + 저장소 전체 `reason` 문자열 29 · Cargo `description` 19 추적 흔적 걷기 `4043eb10`. 게이트 = clippy 0 · 테스트 1,447 / 48 바이너리 · rustdoc `-D warnings` 0(원래 있던 깨진 링크 16 포함 수정) · fmt. 사실과 달라 고친 주석 약 70건(없는 필드 · 함수 · 테스트 · 경로 인용, 「lock-free」 인 Mutex, 수치 오류 2^53 ms · 5.8 billion years, 뒤바뀐 브레이크 피드백 등). 사고 1 = `recomment.py` 블록 겹침으로 `#[derive` 의 `#` 소실 → 판정기가 잡고 도구가 겹침을 거절하도록 수정 | 판정기 · clippy · test · doc |
| **S2** | `plugins/*` · `proto/*.proto` · `servers/agent` · `robot` · `order-sim` · `deploy/` | ✅ **Done (#213)** — analyst-opus 넷 병렬(약 110만 토큰) · 커밋 `26e24fad` · `02c922b6` · `a0c4eb5c` · `add123fa` · `2227c1cb` + 패닉 · 오류 문구의 추적 흔적 `f6625002`. 게이트 = clippy 0 · 테스트 2,497 · rustdoc S2 범위 0(원래 깨진 링크 9 수정) · fmt. 사실 교정 약 100건. order-sim 은 openapi.json 이 없어 재생성 불필요. 곁가지 결함 수정 = `6f6302fd`(agent 같은 버전 재설치) · `7bc1f0e5`(reflector) · `c01b0819`(MPPI) · `04b751d2` · `38b8e77c`(deploy) · 등재 B79 · B80 · B81 | 판정기 · clippy · test · doc |
| **S3** | `servers/fleet` | ✅ **Done (#213)** — analyst-opus 다섯(약 107만 토큰) · 커밋 `70677764` · `453f99d7`(OpenAPI · `generatedFleet.ts` 재생성, 설명만) · `28adf630` · `39a2c616` · `0fb0ac6c` + 미구현 gRPC 문구 `9e613b93` + 루트 TOML 넷 영문화 `86b324d1`(어느 슬라이스에도 없던 자리). 게이트 = clippy 0(기본 · `serve`) · 테스트 2,504 + fleet `serve` 310 · rustdoc fleet 0(원래 깨진 링크 9) · fmt. **사고 1** = 에이전트가 `# Errors` 절 셋을 지움 → clippy 가 잡아 원문 복원 · S1 · S2 전후 절 개수 대조로 다른 누락 0 확인. 곁가지 결함 수정 = `6b5dbbcc`(**conduit 로봇이 첫 작업 뒤 영영 busy** — 완료가 상태 스트림으로 오는데 세션은 이벤트로만 풀었다) · `c33b8f6c`(막힌 Actor 가 틱 전체를 멈춤) · `2f922d29`(보존 설정 PUT preflight) · `7d2ae149`(MQTT listen 주소) · `6f5ca6cb` · `68146564` · 등재 B82 · B83 · B79 보강 | 판정기 · clippy · test · doc · OpenAPI 일치 |
| **S4** | `servers/solution` | ✅ **Done (#213)** — analyst-opus 여덟(약 190만 토큰) · 커밋 `dc1fbb9f` · `5bfa8322` · `9df050be` · `18133488` · `33d070ab` · `212851d4` · `4bca81c4` + 재생성 `b9c74251`(스키마 동일 · 설명만) + 런타임 문구 작업 번호 걷기. 게이트 = **rustdoc 절 대조 0 손실**(지시 보강 효과) · clippy 0(기본 · test-support) · **rustdoc 저장소 전체 0** · 테스트 2,508 · 판정기 코드 0. **백엔드 한글 · 추적 흔적 0.** 곁가지 결함 수정(검증 후보 약 28 → 실제 10 + 목록 밖 N1) = `40a08882`(**재업로드가 기존 릴리스 파일을 지움** · 키 목록) · `458b4703`(**설치본 조직 변경이 다른 칸을 지움**) · `6b090d33`(맵 동시 발행) · `3ce546eb` · `ea526fe5` · `2e3937e2` · `5eeba2a2` · `67d95ec8` · `6550d5a1` · `a276a7bf` · Master 결정 둘 `1fcbabfd`(마지막 Administrator 가드 = 재시드와 같은 상수 · 활동 이력 = Administrator 이상 + 본인) · 등재 B84 · B85 · B86 | 판정기 · clippy · test · doc · OpenAPI 일치 |
| **S5** | `client/src` · `client/e2e` | ✅ **Done (#214)** — analyst-opus 여덟(fleet · layout · masterA · masterB · screens · e2eA · e2eB · shared) + theme 오케스트레이터 · 커밋 `f32f702d` · `92c2ef46` · `c5d0fdf8` · `f6c6c866` · `e8f0a0dd` · `91a56a00` · `a33e7ba4`. 기준선 한글 5,983 · 추적 631 · 한국어 테스트 이름 414 · 단언 메시지 35 → 전부 0. 게이트 = 판정기 0(문자열 = 테스트 이름 · 단언 메시지 · skip 사유뿐) · 지시어 주석 전후 동일 · tsc 0 · eslint 0 · vitest 38 파일 359 · **e2e 전체 130 통과 / 1 skip**. 사실 교정 약 150건(제자리 벗어난 문서 주석 19 · 단언과 다른 테스트 이름 · 거꾸로 적힌 refresh 설명 · 없는 승인 워크플로 등). 도구 결함 셋 수정 `8ac64ca5`(템플릿 리터럴 줄 번호 · 지시어 삼킴 · JSX 0열). 곁가지 결함 수정 = `a1dc13d7`(**알람 해제가 알람 건수에 섞임**) · `10815efa`(편집기 배경 툴팁 해시) · `f8029c8f`(**e2e 가 tsc 밖** — 편입 · 캐스트 14) · `a9bc3e30` · `9f1dde12` · `2676e1d8`(**목록 100건 절단 약 30곳** · 공용 `fetchAllPages`) · `8ab0d6fc` · `17873074` · `7d438590` · `2b4db0a3` · 등재 B87 · B88. 보존 설정 PUT 브라우저 실측 200 · 읽어 되돌림 확인 | G3 · `tsc` · `eslint` · vitest · e2e 전체 1회 |
| **S6** | **i18n — client 5곳만** (미니맵 라벨 셋 · 포트 「단」 · 기본 시나리오 이름) → 로케일 키. 서버 문구 약 110줄은 **TASK-192 · ADR-076** 으로 떼어 냈다(Master #213) | 동작 변경 커밋(G3 밖) · e2e 전체 |
| **S7** | 측정 · 마감 | 회고 리포트와 같은 방법으로 전후 수치 · 규칙 위반 표본 재검사(다른 모델 독립 리뷰 · Sage) · G5 검사기 0 | 수치 기록 |

- **에이전트** = `analyst-opus`(판단이 드는 일). 지시문 = 규칙 절 + 용어집 영문 열 + S0 파일럿 diff 예시 + 「동작 불변 · 주석과 빈 줄만」. 완료는 알림이 아니라 `git status` · G3 결과로 확인한다.
- **규모** — 주석 42.6k 줄 · 에이전트 약 25~30회. S0 뒤 슬라이스마다 Master 에게 소모를 먼저 말한다.
- **커밋** — 크레이트 · 폴더별 `docs(<scope>): …`(주석만) · i18n 은 `feat`/`fix` 로 따로 · 푸시는 CI 정책대로.

## 경계

- 코드 동작을 바꾸지 않는다(S6 제외) — 리팩터링 유혹은 기록만 하고 넘긴다.
- 마이그레이션 SQL 은 대상이 아니다(G1).
- 이 Task 가 도는 동안 다른 코드 Task 를 겹치지 않는다(같은 파일 충돌).
