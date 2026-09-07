# 프로젝트 상태 (Project State)

> 공유 상태 인덱스 — 다음 세션의 AI가 가장 먼저 읽는 프로젝트 현재 상태 요약

---

## 현재 상태 요약

### 핵심 필드

| 항목 | 내용 |
|------|------|
| 프로젝트 | Probe |
| 프로젝트 유형 | Greenfield(신규) |
| 팀 구성 | 확정팀 |
| 팀 규모 | 소규모(1인 + AI 3역할) |
| 협업 모드 | Active(Task 할당 완료) |
| 협업 실행 모드 | **solo** (Master 1인이 Forge/Lux/Sage 좌석 겸임 — 좌석 정의 유지, 역할별 부기 생략. F-06) |
| 현재 Phase | Build |
| 활성 Intent | INT-001 ~ INT-008 (Approved) |
| 활성 Milestone | **MS-005 Fleet · MS-007 Solution Client · MS-008 오더·SW 축 — 3개 병행.** 〔MS-008〕 **TASK-172 운영현황 하루 이력 — 완주 (#170, ADR-056)**: 서버 SQLite 이벤트 인덱스에서 오늘(달력일) 창을 집계·페이지하고, 보존 축(mcap 24h 재생 / ops 30d 집계)이 되감기 바 톱니 다이얼로그로 화면까지 닿았다. **TASK-064 agent 축 Done (#157)** · **TASK-066 오더 축 Done (#159)** · **TASK-067 실3프로세스 Done (#174)**(슬라이스 A·B·C·F1·F2 — 브로커 토픽 ACL 은 결정된 보류 RSK-015). 〔MS-007〕 **Solution Client In Progress** — TASK-160 SW 세 영역 화면(#166 B46-B 까지), TASK-060 관제 뷰, TASK-059 레이아웃 편집기. 〔MS-005〕 **TASK-170 재시작 복구 S0~S5 Done**(ADR-051) · **TASK-171 conduit Phase 1·2 코어 닫힘**(#163) · **B20 로봇 fault 축**(#167~#169, ADR-054·055). |
| 활성 Task | **〔#193〕 ✅ TASK-177 Done — S1 공통 조각 + S2 넷 화면 정합**(`VersionTab` · `EditToggleBar` · `ReferenceTable` · `versionRows` · `useVersionList/useReferenceList` · `MasterDetailShell` 탭 둘 / 「편집 중」 칩 / `footer` / `headerEditor` / 속성 `editor` · 넷 = 규약 인라인 속성 · 작업지시서 셸 · 작업양식 카드 편집(다이얼로그 은퇴) · 배경 이관 + 「편집기 열기」 잠김 · 안내 드로어 · v1 꼬리말 · e2e 21) ▶ 다음 = **TASK-178**(S0 서버: 연동 참조표 · 배치 시 포트 자동 생성 → S1 솔루션 1페이지 → S2 편집기). 시안 괴리 5 = 일괄 시안 정리 회차(Master #193).
**〔#192〕 ✅ TASK-177 S0 서버 정합 Done**(0053 = 넷 한 버전 모델 · restore 3종 · 작업지시서 승인 철거 + 계열 이관 · 작업양식 스냅샷 · 핀 열 · 뷰 6 · tests/versions 3 · 클라 최소 정합) · **✅ TASK-176 Done(#187 신설 → #192 완주)** — 후속 둘(주문 프레임 `Frame` · 「잠김」 칩 + 사유 줄) + 솔루션 브레드크럼 한 칸(`nav.page`) · ✅ 페이지 안내 드로어 Done(`PageGuide` 「?」 + 우측 드로어 380 · 열한 페이지 · 로케일 절 · 소프트웨어 공지 3 + 못 본 공지 점 · 본문 캡션 9종 걷음 · e2e 3) · **✅ TASK-176 작업지시서 · 작업양식 추가 다이얼로그 Done**(원본 = 파일 임포트 \| 빈 것 · 임포트 = 서버가 주는 JSON 왕복[계약 0 · zip 팩 = `*`] · 이름/설명 프리필 · 규칙 위반은 파일 고를 때 · 공통 조각 `SourceChoice` · `FilePickField` 승격 + `BackgroundAddDialog` 이전 · 목록 해시 조각 제거 · 자리 칩 「오더가 채우는 자리 · 노드」 · vitest 6 · e2e 5 재작성). ▶ 다음 = TASK-177 S1 공통 조각(`VersionTab` · `EditToggleBar` · 상세 카드 탭 둘) → S2 넷 화면 → TASK-178.
**〔#191〕 ✅ 디자인 회신 반입(16파일 · 되물음 2 답 · 회신 대기 없음) · ✅ TASK-176 설비 슬라이스 Done(0051 · 포트 배열 · 제조사 필수 · 일괄 추가 + 시안 정합 동승) · ✅ TASK-176 배경 슬라이스 Done(0052 버전 설명 제거 + `restored_from` + 발행자 뷰 · 「+ 추가」 임포트 흡수 · 빈 배경 · 버전 표 발행자/출처/참조 · 되돌리기 확인만 · 참조 솔루션 핀 버전).** ▶ 다음 = TASK-176 작업지시서·작업양식 다이얼로그 → 안내 드로어 → 주문 프레임 → TASK-177 → TASK-178.
〔#190〕 ✅ design-context 정리 · 검수 10건 판정 · 「보관」 · ADR-066 Amendment 1(enable) · ADR-064/065 Amendment 1(버전 설명 제거) · 재상정 6 승인 · 디자인 동기화 요청 · TASK-176 로봇 슬라이스 Done(0050 전역 설정 · 셀 배열 · 로봇 화면 · `SettingsView`).
| 상태 | **Green — #193(2026-09-07~08, 진행): TASK-177 S1 + S2 완주 · 로컬 게이트 = tsc/eslint 0 · vitest 270 · e2e 전체 스위트 91 통과 · 1 skip · 실패 2 = sw-packages(로컬 전제 미충족 · 기존) · 스크린샷 실측(S1 5 · S2 3) · 서버 변경 없음(Rust 게이트 해당 없음) · 코드 커밋 5 전부 `[skip ci]` · 9/21 풀런 전 미검증 코드 커밋 = 25.** 〔직전 #192〕 **Green — #192(2026-09-07, 마감): 커밋 10(코드 5 · 문서 5 · 전부 `[skip ci]`) · 마감 푸시 1회 · 로컬 게이트 그린(tsc/eslint 0 · vitest 265 · e2e 전체 스위트 89 + page-guide 3 · organizations 정정 뒤 통과 · sw-packages 2 = 로컬 전제 미충족 기존) · 스크린샷 실측 5 · 서버 변경 없음(Rust 게이트 해당 없음) · 9/21 풀런 전 미검증 코드 커밋 = 15 + #192 5 = 20 · **S0 는 서버(마이그레이션 0053 · Rust) 변경 — 크로스 OS 위험 없음(경로 · 개행 · 시간 · 프로세스 무관) · 로컬 = fmt/clippy 0 · solution 전 스위트 그린(governance 1 재작성)**.** 〔직전 #191〕 Green — #191(2026-09-06~07, 마감): 커밋 7(디자인 반입 1 · 설비 슬라이스 1 · 배경 슬라이스 1 · 문서 4) · 전부 `[skip ci]` · 마감 푸시 1회 · 로컬 게이트 전부 그린(fmt/clippy 0 · solution 전 스위트 `--no-fail-fast` 2회[sw_instances 옛 테스트 1 정정] · tsc/eslint 0 · vitest 259 · e2e equipments/robots/settings/payloads 7 · app-shell 8 · backgrounds 3 · master-layout/solutions 12 · 전체 82+ 통과 · sw-packages 2 = 로컬 전제 미충족[developer 계정 · 픽스처 OTA 키] 기존) · 9/21 풀런 전 미검증 코드 커밋 = #187 4 + #188 1 + #189 6 + #190 2 + #191 2 = 15.** 〔직전 #190〕 Green — 커밋 7(문서 6 + 로봇 슬라이스 bc0ec4d5 · 전부 `[skip ci]`) · 로컬 게이트 전부 그린(fmt/clippy 0 · probe-world 65 · solution 전 스위트(`--no-fail-fast` 1회) · tsc/eslint 0 · vitest 259 · e2e robots 1 · settings 1 · master 회귀 17) · 미푸시 → 세션 끝 푸시 · 9/21 풀런 전 미검증 코드 커밋 = #187 4 + #188 1 + #189 6 + #190 2.** 〔직전 #189〕 Green — 커밋 17(전부 `[skip ci]` · 9월 규칙) · 로컬 게이트 전부 그린(fmt/clippy 0 · solution lib 121 · auth 10 · authz_sweep 2 · crud 9 · master_batch 6 · tsc/eslint 0 · vitest 254 · e2e users 9 · organizations 5 · payloads 4 · master-layout/robots 14) · 미푸시 → 세션 끝 푸시 · CI 마지막 판정 = 33932430653 success(#186 ⑤) · 9/21 풀런 1회 예정(미검증 코드 커밋 = #187 4 + #188 1 + #189 6).** 〔직전 #188〕 Green — 디자인 2차 요청 A·B·C + ADR-064/065/066 + TASK-175 S0 · TASK-176 서버 계약.
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-09-08 (#193 — TASK-177 S1 + S2 완주 → **TASK-177 Done**. 상세 = [세션로그 #193](../members/lim8603/workspace/session_logs/session_2026-09-07_002.md).) 〔직전〕 2026-09-07 (#192 마감 — TASK-176 완주(다이얼로그 · 안내 드로어 · 주문 프레임 · 「잠김」 칩 · 브레드크럼) + TASK-177 S0 서버 정합(0053). 상세 = [세션로그 #192](../members/lim8603/workspace/session_logs/session_2026-09-07_001.md).) 〔직전〕 2026-09-07 (#191 마감 — 디자인 회신 16파일 반입 · TASK-176 설비 · 배경 슬라이스 Done(0051 · 0052) · 시안 정합 동승. 상세 = [세션로그 #191](../members/lim8603/workspace/session_logs/session_2026-09-06_003.md).) 〔직전〕 2026-09-06 (#190 마감 — design-context 정리 · 검수 10건 판정 · 결정 4 · TASK-176 로봇 슬라이스. 상세 = [세션로그 #190](../members/lim8603/workspace/session_logs/session_2026-09-06_002.md).) 〔직전〕 2026-09-06 (#189 마감 — 디자인 A·B·C + 후속 2판 반입 · ADR-067 · 역할 부여 규칙 · TASK-176 사용자/조직/운반물 화면 · TASK-177/178 신설. 상세 = [세션로그 #189](../members/lim8603/workspace/session_logs/session_2026-09-06_001.md).) 〔직전〕 2026-09-05 (#188 — 디자인 2차 요청 3분할 · ADR-064/065/066 · TASK-175 S0 + TASK-176 서버 계약 · A 회신 반입. 상세 = [세션로그 #188](../members/lim8603/workspace/session_logs/session_2026-09-05_003.md).)
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-09-07_002.md (#193) · session_2026-09-07_001.md (#192) · session_2026-09-06_003.md (#191)
| 팀 구성 | Master(lim8603) + Forge(Backend) + Lux(Frontend) + Sage(Reviewer) |

- `프로젝트 유형`: `Greenfield(신규)` / `Brownfield(기존)`
- `팀 구성`: `1인` / `확정팀` / `사전배분`
- `팀 규모`: `1인` / `소규모(2~5)` / `중규모(6~15)` / `대규모(16+)`
- `협업 모드`: `Inactive(준비 중)` / `Active(Task 할당 완료)`
- `협업 실행 모드`: `solo`(좌석 정의 유지 + 역할별 부기 생략) / `team`(역할별 부기 전부 운영) — 상세는 `decision_authority_matrix.md` §협업 실행 모드 (F-06)
- `현재 Phase`: `Define` / `Design` / `Build` / `Verify` / `Evolve` / `Deliver`
- `상태`: `Green` / `Yellow` / `Red`
- `활성 Intent`, `활성 Milestone`, `활성 Task`는 현재 실제 ID를 적고, 없으면 `없음`으로 적는다.
- `마지막 갱신자`: `Human` / `AI`
- `참조 세션 로그`: 최신 `session_YYYY-MM-DD_NNN.md`

#### 한 줄 상태
> 현재 프로젝트 상태를 한두 문장으로만 요약한다.

**Build Phase — #193(2026-09-07~08): **TASK-177 Done** — S1 공통 조각(`VersionTab` · `EditToggleBar` · `ReferenceTable` · `versionRows` · 훅 둘 · 셸 슬롯 5) + S2 넷 화면 정합(규약 인라인 속성 · 작업지시서 셸 이관 · 작업양식 카드 편집 + 다이얼로그 은퇴 · 배경 이관 + 「편집기 열기」 잠김 · 안내 드로어 · v1 꼬리말) · e2e 21 + 전체 스위트. 다음 = TASK-178.**
〔#192 한 줄 상태〕 **Build Phase — #192(2026-09-07): TASK-176 **작업지시서 · 작업양식 추가 다이얼로그 Done**(원본 = 파일 임포트 | 빈 것 · JSON 왕복 · 공통 조각 `SourceChoice` · `FilePickField`) + **페이지 안내 「?」 드로어 Done**(`PageGuide` 열한 페이지 · 캡션 걷음 · 공지 점) + 주문 프레임 · 「잠김」 칩 · 브레드크럼 한 칸 → **TASK-176 Done** + **TASK-177 S0 서버 정합 Done**(0053 · 넷 한 버전 모델 · 승인 철거). 다음 = TASK-177 S1.**
〔#191 한 줄 상태〕 **Build Phase — #191(2026-09-06~07): 디자인 회신 16파일 반입 + 되물음 2 답 + **TASK-176 설비 슬라이스 Done**(0051 · 포트 배열 · 제조사 필수 · 일괄 추가 + 시안 정합 동승) + **TASK-176 배경 슬라이스 Done**(0052 = 버전 설명 제거 · `restored_from` · `map_version_rows` 발행자 · 「+ 추가」 임포트 흡수 · 빈 배경 v1 · 버전 표 발행자/출처/참조 n · 되돌리기 확인만 · 참조 솔루션 핀 버전 ↑). 다음 = 작업지시서·작업양식 다이얼로그.**
〔직전 #190〕 **Build Phase — #190(2026-09-06): design-context 정리(3,814 → 980줄 · 아카이브 신설) + Master 검수 10건 판정(승인 7 · 정정 2 · 보완 1) + 「보관」 어휘 확정 + ADR-066 Amendment 1(셀은 끄고 안 지움) + ADR-064/065 Amendment 1(버전 설명 제거) + 재상정 6건 승인 + 디자인 동기화 요청 발신 + **TASK-176 로봇 슬라이스 Done**(0050 전역 설정 · `CellArrayField` · `SettingsView` · `robot_instance_rows`). 다음 = 설비 슬라이스.**
〔#189 한 줄 상태 원문 = [state_archive.md](state_archive.md) `#192 마무리 하베스트 이관분` · #188 = `#191 마무리 하베스트 이관분` · #187 = `#190 마무리 하베스트 이관분` · #186 = `#189 마무리 하베스트 이관분` · #185 = `#188 마무리 하베스트 이관분` · #184 = `#187 마무리 하베스트 이관분` · #183 = `#186 마무리 하베스트 이관분` · 상세 2단락 = `#185 마무리 하베스트 이관분`〕
### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **#193 (2026-09-07~08) — TASK-177 S1 화면 공통 조각 + 규약 첫 소비자 → Master 「제안대로 · S2 계속」 → S2 넷 화면 정합 → TASK-177 Done.** 〔S2〕 셸에 `headerEditor` · 속성 `editor` 슬롯 · `ReferenceTable` · `useReferenceList` 추가 → 규약(인라인 속성 · 행 연필 제거) → 작업지시서(패널이 셸을 세움 · 핀 안내 · restore · 삭제 카드) → 작업양식(카드 골격 편집 · 다이얼로그 은퇴 · 늘 v{n+1} · restore e2e v1→v3) → 배경(공통 조각 이관 · 「편집기 열기」 잠김) → 안내 드로어 4페이지 · v1 꼬리말 → e2e 넷 재작성 + 전체 스위트 → 커밋 4. 시안 괴리 5 건 = 일괄 시안 정리 회차(TASK-177.md §남은 것). 〔S1〕 브리핑(git 클린 · 미푸시 0)→Master 「S1 화면 공통 조각부터」→실사(넷 버전 행 = 같은 다섯 칸 · `/versions` 배열 응답 · 시안 넷 = 탭 둘 · 「편집 중」 칩 · 저장 막대 · 되돌리기 확인만)→**공통 조각**(`versionRows.ts` 정규화 + vitest 5 · `VersionTab` · `EditToggleBar` · `useVersionList` · `MasterDetailShell` `tabs`/`editing`/`footer` · common 로케일 3종)→**규약 배선**(카드 읽기 · 헤더 「편집」 = 격자 해제 · 저장 막대 = 핀 안내 · 「버전」 탭 · 되돌리기 → `POST …/restore` · 인라인 Alert 은퇴 · 이름/조직은 아직 행 연필 다이얼로그 = S2)→e2e protocols 재작성→**브라우저 실측**(임시 스펙 + SQL 로 라이브 솔루션이 v1 핀 → 「핀한 솔루션 1곳 → 저장하면 v2」 → v2 → 되돌리기 「v2 제자리 · 출처 v1 에서 복원」 · 스크린샷 5)→표 폭 정정(칸 줄바꿈 금지 · 짧은 일시 · 행 버튼 「되돌리기」)→게이트(tsc/eslint 0 · vitest 270 · e2e protocols 5 · 전체 스위트)→기록. 상세 = [세션로그 #193](../members/lim8603/workspace/session_logs/session_2026-09-07_002.md).
- **#192 (2026-09-07) — TASK-176 완주(작업지시서 · 작업양식 다이얼로그 → 페이지 안내 드로어 → 주문 프레임 · 「잠김」 칩 · 브레드크럼) + TASK-177 S0 서버 정합(0053) + 시안 동기화 의견.** 브리핑→「TASK-176 계속」→실사(서버에 팩 파일 계약 없음)→**추가 다이얼로그 둘 = JSON 왕복 임포트 | 빈 것**(공통 조각 `SourceChoice` · `FilePickField` 승격 · `BackgroundAddDialog` 이전 · 해시 조각 제거 · 자리 칩 「노드」 · vitest 6 · e2e 5)→Master 「시안 동기화 언제까지」→**의견 = 손에 있는 판이 마지막 전면 동기화 · TASK-178 뒤 코드 = SSOT · 디자인은 3조건(새 화면 형태 · 마스터 요청 · 전역 변경)**→**페이지 안내 「?」 드로어**(`PageGuide` 열한 페이지 · `CrudTable.titleAdornment` · 캡션 10곳 걷음 · 소프트웨어 공지 3 + 못 본 점 localStorage · 함정 3 = 로케일 배열 TS2589 · 토스트 z-index · 앱 바 스페이서 · organizations 스펙 #191 뒤처짐 정정)→**주문 프레임**(`Frame` · 로딩/빈 상태도 안) · **「잠김」 칩**(role=radio · 점선 · 사유 줄) · **브레드크럼 `nav.page`**(솔루션 한 칸)→**TASK-176 Done**→「계속」→**TASK-177 S0**: 0053(protocol_versions 발행자/출처 · `work_instruction_versions` 계열 이관 + 승인 DROP · `job_template_versions` 백필 · 핀 열 2 · 뷰 6) · restore 3종 · `/versions` · `/pins` · 작업양식 PUT 항상 +1(⑧) · 핀 기록자 `*` · tests/versions 3 · crud/governance 재작성 · 클라 최소 정합(v{n} · 승인 UI 철거 · 로케일 · 드로어 「버전」 절) · 함정(실행 중 exe 위 빌드 · grep 이 cargo 오류 가림 · 픽스처 스탬프 미러)→마감. 커밋 10 전부 `[skip ci]` · 푸시 1회. 상세 = [세션로그 #192](../members/lim8603/workspace/session_logs/session_2026-09-07_001.md).
- **#191 (2026-09-06~07) — 디자인 회신 반입 + TASK-176 설비 슬라이스 + 배경 슬라이스.** 〔배경〕 「배경슬라이스 시작」→실사(`maps.description` 이미 있음 · 위저드 `description: null` 뿐)→**0052**(DROP `map_versions.description` · `restored_from` · `map_version_rows` 뷰 `created_by_name`) · 발행 3종/복원 본문에서 설명 삭제 · 복원 = 무본문 · `RETURNING id` → 뷰 재조회 · openapi/gen:api · 테스트 정정(`common::admin_username()` — 픽스처 admin 은 `t-map_versions-admin`)→클라 `BackgroundAddDialog`(원본 파일 | 빈 배경 · 배경 설명 · 크기 분석값 잠김 · 빈 v1 폴링) · 위저드 `initialStaged`(업로드 단계 생략) · `mapVersionJobs.ts`(폴링 공용 · `originOf`) · `BackgroundsView`(버전 표 · 되돌리기 확인만 · 참조 솔루션 핀 버전 ↑ · 「새 버전 발행」 · 월드팩 계보 제거 · 편집 = 명칭/배경 설명/조직) · `useMasterDetailSelection.select` · 로케일 3종 · e2e backgrounds 3 재작성 + master-layout→게이트(fmt[정정 1] · clippy 0 · map_versions 15 · 전 스위트 · tsc/eslint 0 · vitest 259 · e2e backgrounds 3 · master-layout/solutions 12 · 스크린샷 2). 〔설비〕 브리핑→Master 「디자인 회신부터 받자」→curl 16/16 → 블록 3 + 📥 3 · §📋 1·8·9 구현 몫 · 되물음 답(접두어 = 서버 전역 한 벌 · 브레드크럼 첫 칸 유지) · 커밋 d2fcbd87→「TASK-176 설비 슬라이스 이어가자」→실사(치수 컬럼 없음 · 전원/인터페이스는 원래 없음)→**0051** `equipment_types.{width,depth,height}_mm` + 뷰 · 검증 · openapi/gen:api→클라(`EquipmentsView` 제조사 필수 · 치수 3칸 · 포트 배열 · 상세 요약 + 격자 · `EquipmentInstancePanel` 일괄 추가 `noun=asset` + 포트 칩 · `equipmentPorts.ts`)→동승(`CellArrayField` 스테퍼 + 점선 · `BatchCreateDialog` `/settings` 링크 `Trans` · 운반물 패널 프리필 · `SettingsView` 정합 · `NAV_SECTIONS` 「시스템」 절 + SideNav 특수 행 제거 + 브레드크럼)→로케일 3종(앵커 삽입 · `json.dumps` 재직렬화는 무관 줄 churn 이라 되돌림)→게이트(fmt/clippy 0 · solution 전 스위트[sw_instances 「조직 필터」 테스트가 `filter[organization_id]` 아닌 bare 파라미터를 써 DB 행 20 넘자 드러남 → 정정] · tsc/eslint 0 · vitest 259 · e2e 7 + app-shell 8[「로봇」 링크 중복 · 5번째 절 반영 정정] · 스크린샷 실측 2). 마이그레이션 번호 = 배경 슬라이스 0051 → **0052** 로 문서 7곳 정정. 상세 = [세션로그 #191](../members/lim8603/workspace/session_logs/session_2026-09-06_003.md).
- **#190 (2026-09-06) — design-context 정리 + Master 검수 10건 판정 + 결정 4(보관 · enable · 버전 설명 제거 · 접두어 전역 설정) + TASK-176 로봇 슬라이스.** 브리핑→Master 「1 정리부터 · 검수 10건 표 · 끝나면 TASK-176」→**design-context 3,814 → 980줄**(닫힌 23절 원문 → `design-context-archive.md` · §📋 열린 것 7 · §📦 요약 + 반입 커밋)→검수 10건 표(Explore 수집 · 15 → 4 압축 불일치 발견)→**Master 판정**: 1·3·4·6·7·10 승인 · **5 설명 = 배경 속성**(버전 설명 범위 확인 중) · **8 접두어 = 사용자 입력 + 전역 설정 기본값**(TASK-176 ⑨) · **9 포트/셀 = enable, 개별 셀 삭제 없음**(ADR-066 Amendment 1 · 「되살리기」 철회 · 새 시안 요청) · 4 → B57 로그인 스로틀 이월 · 2 「은퇴」 낱말 = 「보관」 권고 대기 · 문서 불일치 원장(15건 처분) = 세션로그 #190 §2 · 코드↔시안 괴리 실측(34장: 정합 12 · 부분 14 · 미착수 8)→「보관」 확정(로케일 · e2e · 용어집)→§🔄 동기화 요청→A 「버전 설명 제거」(ADR-064/065 Amendment 1) · B 「6건 승인」(원장 잔여 0)→**로봇 슬라이스**(probe-world `Cell.enabled` · 0050 `solution_settings` + `robot_instance_rows` · `settings.rs` · 배치 접두어 기본값 · `CellArrayField` · `RobotsView`/`RobotInstancePanel` · `SettingsView` · e2e robots/settings + 회귀 17 · 함정 = DataGrid 열 가상화가 좁은 패널의 액션 열을 DOM 에서 지움 · MUI Switch 역할 = `switch` · serve-test 는 `insecure-plaintext` 동반 빌드)→마감. 커밋 8 전부 `[skip ci]`. 상세 = [세션로그 #190](../members/lim8603/workspace/session_logs/session_2026-09-06_002.md).
- **#189 (원문 = [state_archive.md](state_archive.md) `#192 마무리 하베스트 이관분`, R1 — 최근 3세션 = #192·#191·#190)** — 디자인 3판 + 후속 2판 반입 · ADR-067 · 역할 부여 규칙 · TASK-176 사용자/조직/운반물 화면 · TASK-177/178 신설.
- **#188 (원문 = [state_archive.md](state_archive.md) `#191 마무리 하베스트 이관분`, R1 — 최근 3세션 = #191·#190·#189)** — 디자인 2차 요청 3분할(A·B·C) + ADR-064/065/066 + TASK-175 S0 · TASK-176 서버 계약(0046·0047) + A 회신 반입.
- **#187 (원문 = [state_archive.md](state_archive.md) `#190 마무리 하베스트 이관분`, R1 — 최근 3세션 = #190·#189·#188)** — TASK-174 후속 ⓐ~ⓔ · 디자인 1차 수정 반입 · 배경 버전 핀 0045 · ADR-064 · TASK-175/176 신설.
- **#186 (원문 = [state_archive.md](state_archive.md) `#189 마무리 하베스트 이관분`, R1 — 최근 3세션 = #189·#188·#187)**
- **#185 (원문 = [state_archive.md](state_archive.md) `#188 마무리 하베스트 이관분`, R1 — 최근 3세션 = #188·#187·#186)** — 디자인 회신 17파일 반입 + 「이재」·「적재」 라벨 결정 + git 인덱스 복구·푸시.
- **#184 (원문 = [state_archive.md](state_archive.md) `#187 마무리 하베스트 이관분`, R1 — 최근 3세션 = #187·#186·#185)** — 클라이언트 전수 코드리뷰 + 결함/경고 4건 수정(5a654063, Gemini 실험 세션).
- **#183 (원문 = [state_archive.md](state_archive.md) `#186 마무리 하베스트 이관분`, R1 — 최근 3세션 = #186·#185·#184)** — ADR-063 Accepted(규약 = 고객사 조직 기준정보) + Master 시안 검수 3건 + ADR-060 Slice 2 포트 소유 Done · e2e 11.
- **#182 (원문 = [state_archive.md](state_archive.md) `#185 마무리 하베스트 이관분`, R1 — 최근 3세션 = #185·#184·#183)** — ADR-062 설비 세 층 확정 + TASK-173 S1·S2·S3 완주 · e2e 50.
- **#180 (원문 = [state_archive.md](state_archive.md) `#185 마무리 하베스트 이관분`, R1)** — ADR-061 직접 통신 프로파일 모델 + Security green + CI 백로그 #166~#179 크로스OS 그린.
- **#179 (원문 = [state_archive.md](state_archive.md) `#183 마무리 하베스트 이관분`, R1 — 최근 3세션 = #183·#182·#180)**
- **#178 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#175 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#174 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#173 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#171 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#170 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#169 (원문 = [state_archive.md](state_archive.md) `#182 마무리 하베스트 이관분`, R1 — 최근 3세션 = #182·#180·#179)**
- **#168 (원문 = [state_archive.md](state_archive.md) `#171 마무리 하베스트 이관분`, R1 — 최근 3세션 = #171·#170·#169)** — B20 프론트 관통(알람 탭 「활성」 필터) + VDA5050 논의 종결 + TASK-067 슬라이스 C(콘솔 합류·실 알람 end-to-end) + 실사용 발견 결함 4건 배치 수정.
- **#167 (원문 = [state_archive.md](state_archive.md) `#170 마무리 하베스트 이관분`, R1 — 최근 3세션 = #170·#169·#168)** — 로봇 fault 축 B20 착수: 알람 계약 배선 백엔드 6크레이트 관통(ADR-054 · `FleetUpdate.alarms`+`RobotLive.alarm_grade` · 첫 AlarmCleared 발행자 · conduit 첫 발행자 · tracer `conduit_alarms`).
- **#166 (원문 = [state_archive.md](state_archive.md) `#170 마무리 하베스트 이관분`, R1)** — TASK-160 B46-B 강제 종료 액션 관통(`CONTROL_FORCE_STOP` verb · `kill_matching` pid kill · `POST /force-stop` developer · 개체 결속 409 · 확인 다이얼로그 · 실 hung 프로세스 브라우저 관통).
- **#165 (원문 = [state_archive.md](state_archive.md) `#170 마무리 하베스트 이관분`, R1)** — TASK-170 S3b+S3+S5 → S0~S5 Done · ADR-051(SQLite durable · 미션 재구성 명시 진행도·fan-in · 실 프로세스 재시작 "restored 12 orders, 12 missions").
- **#164 (원문 = [state_archive.md](state_archive.md) `#170 마무리 하베스트 이관분`, R1)** — TASK-067 슬라이스 A+B(3서버 mTLS 왕복 `run-local-stack.ps1` · conduit MQTT 로봇 실배선 ADR-053 · F1 Windows ephemeral 포트 충돌 · F2 mTLS 미강제).
- **#163 (원문 = [state_archive.md](state_archive.md) `#167 마무리 하베스트 이관분`, R1 — 최근 3세션 = #166/#167·#165·#164)** — B2 = conduit MQTT+protobuf 전송 실배선(워크스페이스 최초 실 MQTT·`MqttConduitAdapter`/`MqttConduitRobot`·연결방향 역전) + 앱-레벨 ack + mTLS + 오더 래퍼 전선 + adapter I/O 전용 스레드 → Phase 2 코어 닫힘.
- **#162 (원문 = [state_archive.md](state_archive.md) `#165 마무리 하베스트 이관분`, R1)** — conduit Phase 0 심(ADR-052·capability 축·`recovery_policy_for` 조각) + Phase 1 gRPC tracer(삼각모순 해소→ADR-052 Accepted) + Phase 2 매처 게이트·dispatch 완전충실도 · 전송 B 확정(§D6) · 실 DB 검증(docker on).
- **#161 (원문 = [state_archive.md](state_archive.md) `#164 마무리 하베스트 이관분`, R1)** — VDA5050 논의 → `conduit` 네이티브 프로토콜 설계(삼각모순 해소·gRPC L0 형제 어댑터·충실도=Capability·스키마 공개·MVP=gRPC·프로덕션 전송 유보). Phase 0~1 승인.
- **#160 (원문 = [state_archive.md](state_archive.md) `#163 마무리 하베스트 이관분`, R1 — 최근 3세션 = #163·#162·#161)** — 후보 A(order-sim 대조 뷰: `deadline_exceeded` 칸+`orphaned` 줄+`inFlight` 버그수정) + 후보 B(TASK-170 재시작 복구 ADR-051 + S0~S4: `reconcile_binding`→보고계약→`RecoveryPolicy`/`PersistPort` seam·복원 단위=미션·(미션+태스크)⊃VDA5050).
- **#159 (원문 = [state_archive.md](state_archive.md) `#162 마무리 하베스트 이관분`, R1 — 최근 3세션 = #162·#161·#160)** — TASK-066 ③(a:deadline+b:알람 ADR-050) + ④(재시작 생존 관측 tracer) 백엔드 관통 + 미푸시 21커밋 푸시 → TASK-066 종결·TASK-170 신설.
- **#158 (원문 = [state_archive.md](state_archive.md) `#161 마무리 하베스트 이관분`, R1 — 최근 3세션 = #161·#160·#159)** — TASK-064 공식 종결 + 상태/메모리 정리(docs·housekeeping·코드 0).
- **#157 (원문 = [state_archive.md](state_archive.md) `#160 마무리 하베스트 이관분`, R1 — 최근 3세션 = #160·#159·#158)** — TASK-064 ④-d Done → ④ 전부 완성(콘솔 SW 업데이트 주문 다이얼로그 + Fleet `POST /orders` 브리지 · 실 브라우저 E2E 6/6).
- **#156 (원문 = [state_archive.md](state_archive.md) `#159 마무리 하베스트 이관분`, R1 — 최근 3세션 = #159·#158·#157)** — TASK-064 ④-c-②-a(신호→설치) + ④-c-③(완료 loopback) + ②-b(전송 mTLS) → ④ 백엔드 축 관통. 실사가 두 번 계획 정정(③ 전용 포트→기존 채널 · ②-b loopback 이미 경화).
- **#155 (원문 = [state_archive.md](state_archive.md) `#158 마무리 하베스트 이관분`, R1 — 최근 3세션 = #158·#157·#156)** — TASK-064 ④-b-②b 주차·hold(service_point 최근접 핀·Order:Mission 1:N) + ④-c-① Fleet→Solution 준비 신호(전용 포트 47421·tracer).
- **#154 (원문 = [state_archive.md](state_archive.md) `#157 마무리 하베스트 이관분`, R1 — 최근 3세션 = #157·#156·#155)** — TASK-064 ④-b-②a 배차 전 로봇 핀 + `Move.robot` 소비처(미션 서는 즉시 선-바인딩·배정 코드 무변경·`UnknownRobot`).
- **#153 (원문 = [state_archive.md](state_archive.md) `#156 마무리 하베스트 이관분`, R1)** — TASK-064 ④-b-① 작업양식 펼치기 엔드투엔드(InitFleet 인계 → TemplateRegistry + `{자리}` 치환 → 미션 · `SubmitOrder` 전선 확장 D6 · 신규 13, 전 게이트 그린).
- **#151 (원문 = [state_archive.md](state_archive.md) `#154 마무리 하베스트 이관분`, R1 — 최근 3세션 = #154·#153·#152)** — TASK-167 잔여 · TASK-168 로봇 층 세 축 분리 + teleop 결선 · TASK-064 ④-a(`OrderIntent` 4변형 포트 계약, 이동 주문 접수).
  〔직전〕 **#150 — TASK-166 Done (①②③④).** 〔③ 표면〕
  ⓐ **`safetyState` 수용**(`ActiveEmergencyStop` + `SafetyState` 신설 · `fault_from_vda5050` 이
  이제 안전 상태도 본다 · **E-Stop 이 FATAL 을 이긴다** · `EmergencyStopRelease` 는 **관측 칸**) ·
  ⓑ **`RobotStatus` 5→9값**(선언 순서 = 서열: 통신없음 > 모드 > 이상 > 활동) ·
  ⓒ **`RobotLive` +4칸 전부 `Option`**(되감기 옛 세그먼트) + openapi·클라 재생성 ·
  ⓓ **`HealthGrade` 판정 은퇴** + `reported` 신설 + `can_accept_work()` 삭제.
  화면 최소 = 로케일 ko/en/zh 4라벨 · `STATUS_TONE` **두 벌 → 한 벌** · `LayoutCanvas` 는
  **손으로 적어 둔 5값 미러**를 생성 타입 참조로 바꿔 드리프트 자리를 없앴다.
  ⚠ **`serve` 피처가 #148 이후 컴파일 안 됨** — 고쳤고, **검증 명령이 두 줄**임을 TASK 문서에 박았다.
  ⚠ **TASK-169 신설**(B26 승격) — 운반물 보유 잠금.
  〔④ 화면〕 좌측 띠 + **ID 옆 모드 태그**(수동 보라 · 정비 청회색 · **자동은 무표식** ·
  알 수 없음은 점선) · 팝업 태그 + **비상정지 해제 주체** · 둘째 줄 = 실행 상태+보류 ·
  CSV 3칸 · 로케일 ko/en/zh · `health` 칸 제거.
  ⚠ **시안이 ③ 의 결함을 드러내 로스터를 되돌렸다** — 시안은 **칩(활동)+태그(모드)를 함께**
  세운다. 접으면 *「수동인데 작업 든 로봇」* 의 활동이 사라지고 §4-C 불변식도 깨진다 →
  **`RobotStatus` 5값 복귀**(모드는 `RobotLive.mode` 로 이미 따로 간다 · **D2 는 자리가 진다**).
  ⚠ **색은 취향이 아니었다** — 잠정 황색이 IEC 어휘로 **「이상」**이라 계약에서 고친 오독의
  재발이었다 → **`docs/hmi/` 신설**(Master 지시). ⚠ **되감기 가드** = `runState` 의 존재로 옛
  프레임을 가른다. **브라우저 실측 완료**(스텁 임시 패치 → 확인 → 되돌림, diff 0).
  ⚠ **실측 발견** — vda5050 어댑터를 **어느 서버도 안 문다** → 도는 시스템의 모드는 늘
  `Automatic`(태그의 실효 도래 = **B2**) · **관제 WS 는 라이브 솔루션이 있어야 붙는다**.
  검증 = 기본 **2239** + serve **207** · vitest **206** · 브라우저.
  상세 = [tasks/TASK-166.md](../04_implementation/tasks/TASK-166.md) §15~§17 ·
  [tasks/TASK-169.md](../04_implementation/tasks/TASK-169.md) ·
  [docs/hmi/](../../docs/hmi/indicator_colour_requirements.md).
  **다음 = TASK-166 슬라이스 ③ 원복귀.**
  〔직전〕 **#148 이전** 원문 = [state_archive.md](state_archive.md) `#151 마무리 하베스트 이관분`.
- **직전 완료 스트림:** MS-005(TASK-044~051+104, Fleet Server) · MS-003(TASK-014~019, Solution Server) · MS-010(TASK-081~089+107~110, Device/Attachment) · MS-004 Infra(TASK-123A~H clippy drift 종결).
- **상세 이력은** [state_archive.md](state_archive.md) + 각 세션 로그 / `04_implementation/task_registry.md` / `milestones/MS-*.md` **로 이관.**

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-175** | **배경 에디터 (벡터 편집 · 보정 · 새 버전 발행)** | Forge + Lux | **Planned (#187)** | 2026-09-05 (#187) | **S0 서버 계약 Done (#188)** — 회전 CRS · probe-vec 발행 · 빈 배경 · 소스 조회 · 복원 발행 · 폴더 공유. S1 화면은 B 회신 뒤. 상세 = [tasks/TASK-175.md](../04_implementation/tasks/TASK-175.md) |
| **TASK-176** | **기준정보 보강 (디자인 1차 수정 ②③④⑤⑥ + ⑧⑨)** | Forge + Lux | **Done (#192)** | 2026-09-07 (#192) | **화면 = 사용자 · 조직 · 운반물 (#189) · 로봇 (#190) · 설비 · 배경 (#191) · 작업지시서 · 작업양식 다이얼로그 (#192) Done · ⑨ 전역 설정 Done (#190) + `SettingsView` 시안 정합 (#191)** — 다이얼로그 = 원본(파일 임포트 \| 빈 것) · 임포트 = 서버 JSON 왕복(계약 0 · zip 팩 `*`) · 공통 조각 `SourceChoice` · `FilePickField`. **안내 드로어 · 주문 프레임 · 「잠김」 칩 · 브레드크럼 Done (#192) → TASK 완주. 인계 = TASK-177(버전 탭 · 참조 솔루션 표 · 드로어 「아직 없는 것」 절) · TASK-178(배치 시 포트 자동 생성).** 〔#191 원문〕 배경 = 0052(버전 설명 제거 · `restored_from` · 발행자 뷰) · 「+ 추가」 = 파일 | 빈 배경(임포트 흡수 · 배경 설명 · 크기 분석값 잠김) · 버전 표 발행자/출처/참조 n · 되돌리기 확인만 · 참조 솔루션 핀 버전 ↑ · 「새 버전 발행」. 다음 = 작업지시서·작업양식 추가 다이얼로그 → 안내 드로어 → 주문 프레임. 〔설비 · 배경 계획 원문〕 배경(0052 = `maps.description` + 버전 설명 제거 + `restored_from` · 「+ 추가」 임포트 흡수 · 빈 배경) → 작업지시서·작업양식 다이얼로그 → 안내 드로어 → 주문 프레임(작음). 상세 = [tasks/TASK-176.md](../04_implementation/tasks/TASK-176.md) |
| **TASK-177** | **공통 버전 모델 UX (배경 · 규약 · 작업지시서 · 작업양식, ADR-065)** | Forge + Lux | **Done (#193)** | 2026-09-08 (#193) | **S2 넷 화면 정합 Done (#193) → TASK 완주** — 규약 인라인 속성(`headerEditor` · 속성 `editor`) · 작업지시서 셸 이관 · 작업양식 카드 편집(다이얼로그 은퇴 · 늘 v{n+1}) · 배경 공통 조각 이관 + 「편집기 열기」 잠김(TASK-175) · `ReferenceTable` · `useReferenceList` · 안내 드로어 4페이지 · v1 꼬리말 · e2e 21. 인계 = 시안 괴리 5(일괄 정리 회차) · 배경 편집 다이얼로그 잔존 · 핀 기록자 `*`(오더 축). 〔S1 #193〕 `VersionTab`(표 + 되돌리기 확인 · 결과 = 핀/제자리) · `EditToggleBar`(취소 · 저장 · 핀 안내 3형) · `versionRows`(`toVersionRow` · `sortNewestFirst` · `pinNoteFor`) · `useVersionList` · `MasterDetailShell` `tabs`/`editing`/`footer` · common 로케일 · **규약 = 첫 소비자**(카드 읽기 → 「편집」 → 저장 막대 → 버전 탭 → 되돌리기 실측 · e2e 5). 판단 3 = 행 버튼 「되돌리기」(폭) · 핀 없을 때도 제자리 안내 · 되돌리기 결과 = 서버 규칙. **다음 = S2 넷 화면**(규약 인라인 속성 · 작업지시서 셸 이관 + 토글 · 작업양식 카드 편집 + 다이얼로그 은퇴 · 배경 `VersionTab` 이관 + 「편집기 열기」 · 안내 드로어 절 · v1 꼬리말 · e2e). 〔#192〕 **S0 서버 정합 Done** — 0053(스냅샷 3표 · 핀 열 2 · 뷰 6 · 계열 이관 · 승인 DROP) · restore 3종 · `/versions` · `/pins` · tests/versions 3 · 클라 최소 정합(`v{n}` · 승인 UI 철거). 핀 기록자 `*`(오더 축). 상세 = [tasks/TASK-177.md](../04_implementation/tasks/TASK-177.md) |
| **TASK-178** | **솔루션 1페이지 + 레이아웃 편집기 개편 (디자인 2차 C)** | Forge + Lux | **Planned (#189)** | 2026-09-06 (#189) | 디자인 C 회신 반입 완료. S0 서버(연동 참조표 `GET /solutions/{id}/reference-sheet` · 배치 시 포트 자동 생성 + `cell.label` 복사) → S1 솔루션 1페이지 → S2 편집기(TASK-174 ⓕ · #179 이월 흡수). 상세 = [tasks/TASK-178.md](../04_implementation/tasks/TASK-178.md) |
| **TASK-174** | **규약(직접 통신 프로파일) 기준정보 구현 (ADR-063)** | Forge + Lux | **Done (#186) — ①~⑤ 완주** | 2026-09-05 (#186) | ✅ **①~⑤ 전부 (#186).** ③ = probe-world `Equipment.direct_comm{protocol_id, timeout_overrides}` + 오버레이 검증(존재·**표준 ∨ 솔루션 조직**·인덱스<단계 수) + GET 조인(`protocol_name/medium/version/stage_count/is_system`) + 0043 참조 카운트(핀 ∪ 오버레이) · ④ = `Solution.protocol_pins`(초안=오버레이 참조×head · 은퇴=유지+스냅샷 검사) + compatibility 게이트 · ⑤ = AppShell 「규약」·`ProtocolsView`(격자 저작·복제·삭제 가드)·편집기 `EquipmentProtocolSection`(카탈로그=표준+솔루션 조직·오버라이드)·매니페스트 「규약 핀」 행·조직 참조 9 · e2e 5/5 · 회귀 15/15 · CI 33931174095 success. **미착수** = Port 통신 ID(RF, `Port.comm_id` 계약) · 표 행 액션이 표준 행에도 보임(공용 CrudTable). 상세 = [tasks/TASK-174.md](../04_implementation/tasks/TASK-174.md). 〔① 원문〕 ✅ **① 서버** — 0042 `protocols`(조직 소유·`is_system`·매체·템플릿·방향·접점 레벨·`version`·본문 JSONB[신호맵 2방향 + 단계 = 신호 이름 배열]) + `protocol_versions`(핀이 읽는 스냅샷) + `solutions.protocol_pins`(④가 채움) + 시드 6(이재/적재 RF·IR 11단계 · 도어·충전기 초안) + `GET/POST /protocols` · `GET/PUT/DELETE /{id}` · `POST /{id}/clone` · `GET /{id}/versions[/{v}]` + 규칙(시스템 409 · 핀 삭제 409 · 초안 아닌 솔루션이 head 핀 → PUT = 새 버전) + 조직 참조 13. 검증 solution 전 스위트 그린 · protocols 3 · clippy/fmt/tsc/eslint 0 · 커밋 044c08ab · CI 33930228137. **다음 = ② 목록 계약**(현행 `page`·`page_size`·`filter[name]` vs 시안 `size`·`q` — 실사 후 결정) → ③ 오버레이 `Equipment.direct_comm{protocol_id, timeout_overrides?}` 검증(존재·조직 일치) → ④ 승격 시 핀 채움 + 게이트 → ⑤ 화면(+ 조직 참조 다이얼로그 `protocols` 항목). 상세 = [tasks/TASK-174.md](../04_implementation/tasks/TASK-174.md) |
| ~~**TASK-172**~~ | ~~운영현황 하루 이력 (서버측 보존·집계, 달력일)~~ | Forge + Lux | **S0~S3 + S4a·S4b Done → 완주 (#170)** | 2026-08-23 (#170) | ✅ **완주.** 〔S4b #170〕 보존 설정 UI = **되감기 바 톱니 → 다이얼로그**(시안 회신이 Master 개입 3건으로 전역 페이지에서 이동 — 보존값은 관제[fleet]마다 다르므로 대상이 화면에 서야 한다). `RetentionSettings.tsx`·RewindBar 톱니·`getRetention`/`putRetention`·RBAC `fleet:configRetention`(사다리 구현). vitest 235·e2e 24/24 실 스택 왕복. 〔S4a #170〕 fleet 소유·영속(`retention_config.json`=SSOT)·런타임 실효 `GET/PUT /config/retention`(Administrator+ 사다리 게이트)·읽기전용 경계. serve 249·rewind 통합 13·실 바이너리 왕복(operator 403·admin 영속). 〔S3 #170〕 프루닝을 이벤트 결속→**실 벽시계·유휴 안전**(채널 `std::sync::mpsc`·startup+시간 기반·`RETENTION_DAYS_DEFAULT` SSOT). **Master 결정 = mcap(24h 재생)↔ops(30d 집계) 두 축 유지 + 관계 문서화.** ⚠ 후속(선택) = S2b 교차 run 벽시계 정밀도. 〔S0~S2 #169〕 **S2 클라 배선 Done — 카운트=목록 서버 원천.** S2a=심각/경고/정보를 `/timeline/summary`(오늘·자정 리셋·503/되감기 폴백). S2b=패널 피드가 `timeline`+`/timeline/list` older dedup 병합(접속 자동 첫 페이지·「더 보기」 id 커서·소진 시 사라짐→카운트=목록 일치·라이브 전용). vitest 231·**e2e 23/23**(서버 7>라이브 1·더 보기 페이징·실 스택). **다음=S3** 30일 프루닝 정착(writer 가 이미 함)→S4 설정 페이지. ⚠ S2b 교차 run 벽시계 후속. 〔S0([ADR-056](../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md))·S1 서버 집계 Done.〕 S1a=인덱스 SQLite 모듈(`timeline_index.rs`·`ops_events` wall_ms 인덱스·summary/list/prune)+writer 스레드(recorder 패턴)+serve 세 번째 sink(`update.events`→IndexRow)+bin 배선(녹화 결속·보존 30일 env). S1b=`GET /timeline/summary`·`/timeline/list`(달력일 `chrono::Local` 자정·bearer·503·spawn_blocking·페이지드 id 커서)+openapi/client 재생성+**실 소켓 통합 테스트 3**. 검증 fleet serve 241+통합·clippy/fmt 0. **다음 = S2 클라 배선**(카운트=집계 소비·목록=페이지·라이브 오늘창 증분)→S3 프루닝→S4 설정 페이지. 원칙=카운트=목록 한 원천(#168). 상세 = [tasks/TASK-172.md](../04_implementation/tasks/TASK-172.md) |
| **TASK-067** | **실3프로세스 실기동 / 오케스트레이션 + conduit MQTT 로봇** | Forge | **슬라이스 A+B Done (#164)** | 2026-08-22 (#164) | ✅ **A = 3서버 mTLS 왕복**(order-sim→mTLS gRPC→Fleet→스텁 로봇→OrderCompleted, `run-local-stack.ps1`) · **B = conduit MQTT 로봇 실배선**(ADR-053, 브로커 Fleet 내장): `MqttConduitAdapter`→fleet-serve(임베디드 rumqttd)·신규 `conduit-robot` 실 프로세스 **작업 할당 왕복**·**Fleet 재시작→동일 결과**(로봇 끈질긴 재연결). ⚠ Master 어휘 "배차"❌→작업 할당. 잔여 = TASK-170 mid-task 영속 · Solution SyncSimulation · 경화 F1/F2. 검증 conduit 7·clippy/fmt 0. 상세 = [tasks/TASK-067.md](../04_implementation/tasks/TASK-067.md) · [ADR-053](../03_design_artifacts/adrs/ADR-053_Conduit_MQTT_Broker_Placement.md) |
| ~~TASK-159~~ | ~~소프트웨어 3층 도메인 (`sw_instances` + 조직 소유)~~ | Forge | **Done (#141)** | 2026-08-06 (#141) | ✅ **ADR-046 실행 1단계 완료** — 마이그레이션 0029 + 뷰 · CRUD · 조직 스레딩 8→9(3곳 동시) · authz 3행. 전 스위트 그린 + **양성 대조 2건**. 커밋 3건. **다음 = 2단계 TASK-064**(`servers/agent` — 브로드캐스트 발견) |
| **TASK-064** | **`servers/agent` (발견 · 등록 · 헬스 · 원격 설치 · 코디네이션)** | Forge | **Done (#157) — ①②③ · ④-a·b·c·d 전부** | 2026-08-14 (#157) | ✅ **④-d 콘솔 주문 다이얼로그 + 브리지 (#157)** — 콘솔이 SW 업데이트 주문을 낸다. Fleet `POST /orders`(B33 첫 실물·`OrderSource::Console` B27·`ws_router` TLS 상속·admit 동기) + 다이얼로그(시안). `process_order` 추출로 host-drain 과 한 벌 admit(#146). 실 브라우저 E2E 6/6. ⚠ 실 3서버 왕복·per-robot 거부 이월. [설계 §11](../03_design_artifacts/design_decisions_sw_update_order.md). 〔#144 이하 ③-b/③-a/② 서사는 세션로그·`task_registry`〕 ✅ **③-b 설치 국면 (#144)** — `manifest`(**아티팩트 안의 `probe-manifest.json`** — Master 결정, 서명이 절차까지 덮는다) · `install`(안전→재검증→해제→bat→기동→`Alive`→**포인터 이동**) · **스스로 롤백**(원장 옛 줄이 재료라 Solution 없이 성립) · `peers/book`(설치가 손잡이를 갈아 끼운다) · 마이그레이션 **0030**(TASK-065 결속 FK 2). **실기동 관통 + 진짜 롤백 1회.** ⚠ **이름 3곳 일치**가 후속 후보. **다음 = ④ 오더 축**(선행 = TASK-166). 〔③-a〕 전송 국면 — `ReleaseDeliveryService`(Solution, 같은 47420) · agent `trust`/`store`/`stage` · **TASK-149 `sign-package` 를 한 몸으로**. **바이트는 당겨 온다**(D1) · 받는 자리 ≠ 보관 자리 · **키는 목록**(회전 창) · 실패는 스트림 **마지막 프레임**. 실기동 = 서명→업로드 201→`Stage` RPC→디스크, **양성 대조**(남의 키 = 거절 + 잔재 0). **다음 = ③-b 설치 국면**(`manifest`/`install`/롤백 + TASK-065 결속 FK) · 💬 **압축 포맷 Master 확인 대기**(zip 권장). 〔②〕 관통(a+b) — `managed_sw.proto` 신설(**import 0** · 영문 · 벤더가 받는 유일한 파일) · agent `peers/`+`supervise.rs` · `Control` 이 **거부를 존중** · order-sim 이 **첫 관리 대상 SW**. 판정은 소켓 없는 층 · **무응답 = Hold** · `peer_port=0` 은 선언이라 진행 · 아래 축은 **loopback 평문 기본**. 실기동 3프로세스 확인. 〔②-b〕 **헬스 축** — `AgentReportingService` · **Solution 인바운드 gRPC 47420**(이 리포 첫 인바운드) · **한 틱이 두 방향**(위 보고 + 아래 `PushHostHealth`) · 샘플러는 전용 스레드(`SysinfoBackend` 가 `Send` 아님). **4프로세스 실기동에서 원장이 `Unreachable` → `Running`**. **다음 = ③ 두 국면**. ⚠ **mDNS 크로스 OS 미확인** + ⚠ **`.github/` 변경 미검증** — 9/1 CI 리셋 후 최우선. 상세 = [tasks/TASK-064.md](../04_implementation/tasks/TASK-064.md) |
| **TASK-160** | **소프트웨어 세 영역 화면 (패키지 · 릴리즈 · 인스턴스 + agent 발견)** | Forge + Lux | **슬라이스 0·1·2 Done · B46-A Done (#165) · B46-B Done (#166)** | 2026-08-23 (#166) | ✅ **#166 B46-B 강제 종료 액션** — `CONTROL_FORCE_STOP` verb(안전 질의 우회) + `SystemMonitorPort::kill_matching`(pid kill·이름 재사용 가드) + `Supervisor::force_stop`(persisted_pid→OS kill→Stopped, 멱등·NotOurs) + `POST /sw-instances/{id}/force-stop`(`require_force_stop`=developer·**개체 결속분 409 거절**=관제 질의 선행 TASK-064 ④) + 클라 버튼(무응답에서만·확인 다이얼로그·로케일 3종). Master 승인 = 새 verb(별도 RPC 아님). 검증 probe-system 35(실 OS kill)·agent 81·solution 107+sw_instances 15+authz_sweep 2·vitest 214·clippy/fmt/tsc/eslint 0. **실 hung 프로세스 브라우저 관통 실측 완료(#166) — 이월 없음**(agent 재시작 생존 ping→원장 무응답→브라우저 강제 종료→ping 실제 kill·Stopped). 상세 = [tasks/TASK-160.md](../04_implementation/tasks/TASK-160.md §B46-B). 〔#165 B46-A〕 5번째 상태 「무응답」 관통(`process_matches`·pid 영속·마이그 0038). | 〔#165 착수 전 문서 드리프트 정정: 세 계획 슬라이스는 #145~#147 에 완료였는데 헤더가 「슬라이스 0」에 머물러 있었다.〕 〔직전 문서 드리프트 정정: 세 계획 슬라이스는 #145~#147 에 완료였는데 헤더가 「슬라이스 0」에 머물러 있었다 — 코드에 `SoftwareView`+3패널+observe/control/install 다 있고 #147 브라우저 실측.〕 상세 = [tasks/TASK-160.md](../04_implementation/tasks/TASK-160.md). 〔#146 조직 축 재정렬〕 — ADR-030 **Amendment 1**(조직=**소유자** · **제조사도 조직**(`manufacturer_id` 3곳) · 설치본 조직은 **그 호스트 agent 에서 상속**) + 마이그레이션 **0033**(`name` UNIQUE · 문자열→FK 이관 · `agent_instance_id` 자기참조 FK). **승인 폼은 이름을 안 받는다**(Master #146 — 서버엔 지을 이름이 없고 로봇·설비는 개체가 준다). 〔**결함 4건**〕 `apply_frame` 상태 갱신이 **0031 이후 죽어 있었고**(없는 컬럼 · raw SQL 이라 컴파일 통과 · 실패는 로그 한 줄) 매칭 열쇠가 **이름**이었으며, **`npx tsc --noEmit` 이 아무 파일도 안 봐서**(빌드는 `tsc -b`) 기존 오류 2건이 숨어 있었다. 검증 = solution **203** · agent 72+13 · vitest 197 · **`tsc -b` 처음 0** · backfill 실측(옛 모양 4행 심어 태움, 원장 delta 0). 커밋 **6건**. **시안 변경 3건 추가**(F-1~F-3 — §다음 시작점). **다음 = 시안 반영 확인 → 슬라이스 1.** 〔#145 슬라이스 0〕 **서버 도메인 정렬** — 마이그레이션 **0031**(계열 실체화 + **OS 축**). `sw_packages`(계열 신설) → `sw_releases`(옛 표 개명) → `sw_release_artifacts`(OS별 빌드) → `sw_instances`(**아티팩트를 가리킨다**). **D1** = OS 마다 릴리즈 행이 아니다(같은 버전의 두 빌드는 한 판). **D3** = 배포 대상은 **라벨**이고 관문이 아니다 — 거르는 것은 OS 하나(Master #145). 조직은 **손대지 않았다**(설치본이 각자 든다 — 시안의 자물쇠가 틀렸다). 승인이 **후보가 알린 OS 로 빌드를 집는다.** 검증 = solution 194 · agent 72+13 · clippy/fmt/tsc/eslint 0 · vitest 197. **다음 = 슬라이스 1 원격 조작 REST 표면**(agent RPC 는 #142~#144 에 이미 있고 화면이 부를 REST 만 없다) → 슬라이스 2 화면 3탭(+이월 **B44**). 💬 **시안 수정 3건 Master 대기.** 상세 = [tasks/TASK-160.md](../04_implementation/tasks/TASK-160.md) |
| ~~TASK-166~~ | ~~로봇 상태 축 분리 (모드=물리 키 / 활동 / 이상)~~ | Forge + Lux | **Done (#148·#150)** | 2026-08-10 (#150) | ✅ **①~④ 전부.** ④ 에서 **③ 의 로스터 확장을 되돌렸다**(시안이 칩+태그 **두 축**을 함께 세운다 — 접으면 「수동인데 작업 든 로봇」의 활동이 사라진다). 색은 **규격이 예약한 의미를 비켜 간 축**을 쓴다 → `docs/hmi/` 신설. ⚠ **모드의 실효 도래는 첫 실어댑터(B2)** — vda5050 어댑터를 어느 서버도 안 문다. 상세 = [tasks/TASK-166.md](../04_implementation/tasks/TASK-166.md) §17 |
| ~~TASK-161~~ | ~~주문 출처를 어댑터가 선언 (`MES`/`WMS`)~~ | Forge | **Done (#141)** | 2026-08-06 (#141) | ✅ `HostInterfacePort::system()`(기본값 없음) + `HostSystem` + 어휘 대문자(`as_wire`). **원장이 더 이상 거짓을 말하지 않는다.** 워크스페이스 108 스위트 그린 |
| **TASK-060** | **관제 뷰 (실시간 맵 · KPI 스트립 · 되감기)** | Lux | **In Progress** | 2026-08-04 (#134) | 슬라이스 1~2 + 되감기 재생기(ADR-042) Done. 잔여 = **B11**(오더/미션 추가 다이얼로그 — 오더 축이 섰다 · 복수 라이브+검색 = IA-Q6 · 실시간 KPI · WebRTC = TASK-106) + **B37 맵 내부 시안 요소** |
| ~~**TASK-066**~~ | ~~servers/order-sim (오더 시뮬레이션)~~ | Forge | **Done (#159) — 종결·이월 라우팅** | 2026-08-21 (#159) | ✅ **①②③(a+b)④(관측 tracer) 전부 관통 → 종결 (#159).** 계획 4슬라이스 전부 자기 몫 관통(반쯤 버려진 것 없음). 이월 라우팅: ④ 지속·로봇복구·재커미션 → **TASK-170 신설**(ADR 후보) · DB 왕복+실 3프로세스 → TASK-067 · 대조 뷰 반영 → 프론트(도래 시) · 실패 페이로드 위치 → TASK-169 · 상시 알람 패널 → 로봇 fault 축 B20 · 복수 라이브 → TASK-060. fleet lib 223·order-sim 58 그린. R2 churn-금지(방금 완료·맥락 영향)로 유지, 다음 정리에서 퇴장. 상세 = [설계 노트](../03_design_artifacts/design_decisions_order_deadline.md) · [ADR-050](../03_design_artifacts/adrs/ADR-050_Order_Alarms_Are_Events.md) |
| **TASK-059** | **레이아웃 편집기 (CAD 임포트 · Zone/Route 편집)** | Lux | **In Progress** | 2026-07-25 (#107) | 059A · 059B-A · 059B-B tracer Done(#099·#100·#107). 잔여 슬라이스는 트리거 대기 |
| **TASK-152** | **ports API 표면 경화 (ADR-019 §4 이행 장치)** | Forge | **In Progress** | 2026-07-21 (#104) | ①~④ Done. **⑤ 분리 이월** — 첫 실어댑터 착수 전 |
| ~~TASK-058E~~ | ~~솔루션 라이프사이클 뷰~~ | Lux + Forge | **Done (#092)** — ⚠ **#141 정정** | 2026-08-06 (#141) | **이 표에만 `Planned` 로 남아 있었다.** 원장(`task_registry.md`)은 `Done (#092, Sage Review 반영)` 이다 — #136 ⑨가 고친 것과 **같은 클래스**(활성 표에 완료 행이 남는 드리프트)의 잔존 1건. 다음 정리에서 이 행은 퇴장 |

- **이 표는 "바로 재개할 것"만 든다** — Done/Cancelled 행 11건은 #136 정리에서 [state_archive.md](state_archive.md) `#136 정리 이관분` 으로 옮겼다(완료분 SSOT = `task_registry.md`). 전수 현황은 [work_status_snapshot.md](work_status_snapshot.md).
- `상태` 값은 `Planned` / `In Progress` / `Review` / `Done`을 사용한다.
- `담당`, `상태`, `마지막 갱신일`, `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---

## 다음 시작점

> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

**▶ 다음 = TASK-178 솔루션 1페이지 + 레이아웃 편집기 개편** — S0 서버(연동 참조표 `GET /solutions/{id}/reference-sheet` · 배치 시 포트 자동 생성 + `cell.label` 복사) → S1 솔루션 1페이지(디자인 C) → S2 편집기(TASK-174 ⓕ · #179 이월 흡수). 상세 = [tasks/TASK-178.md](../04_implementation/tasks/TASK-178.md). ✅ **TASK-177 Done(#193)** — 넷 공통 버전 UX 완주 · 시안 괴리 5 = 일괄 시안 정리 회차(Master #193 「나중에 한번에」). 로컬 = docker `probe-postgres` up · `solution-serve-test` :8080 기동 중. 푸시는 세션 끝 1회 `[skip ci]`.
〔#193 S1 마감 원문〕 **▶ 다음 = TASK-177 S2 넷 화면 정합** — 규약(이름 · 조직 · 매체 · 접점을 카드 안 인라인으로 · 지금은 목록 행 연필 다이얼로그) → 작업지시서(`MasterDetailShell` 로 이관 + 탭 둘 + 편집 토글 · 「편집」 다이얼로그 은퇴 · 승인 어휘 0) → 작업양식(카드 안 골격 편집 + 토글[저장마다 v{n+1} 안내] · 버전 탭 · `MissionSkeletonEditor` 다이얼로그 은퇴) → 배경(`BackgroundMapVersions` → `VersionTab` · 「편집기 열기」 · 참조 솔루션 표 넷 공통) → 안내 드로어 「아직 없는 것」 절 → 「편집과 버전」 · 「되돌리기」 · v1 꼬리말 · e2e 넷 → TASK-178. ✅ **TASK-177 S1 Done(#193)** — 공통 조각 + 규약 첫 소비자 실측(세션로그 #193). 인계 메모 = [tasks/TASK-177.md](../04_implementation/tasks/TASK-177.md) §S1 에서 S2 로 넘기는 것. 로컬 = docker `probe-postgres` up · `solution-serve-test` :8080 기동 중(스크래치 `start-server.sh`). 푸시는 세션 끝 1회 `[skip ci]`.
〔#192 마감 원문〕 **▶ 다음 세션(#193) = TASK-177 S1 화면 공통 조각** — `VersionTab`(버전 · 발행 시각 · 발행자 · 출처[저장 / v{n} 에서 복원 / 임포트] · 참조 n · 「현재」 칩 · 되돌리기 확인만 = `BackgroundsView` 버전 표를 공통화) · `EditToggleBar`(읽기 → 「편집」 · 저장 막대 「핀한 솔루션 n → 저장하면 v{n+1}」 · 취소 / 저장) · 상세 카드 탭 둘(구성 · 버전) → S2 넷 화면(규약 · 작업지시서 · 작업양식 · 배경 정합 + e2e) → TASK-178. ✅ **TASK-177 S0 Done(#192 · 0053)** · ✅ **TASK-176 Done(#192)**. 푸시는 세션 끝 1회 `[skip ci]`(9/21 풀런 전 미검증 코드 커밋 = 20 · #192 는 서버 0053 포함 — 풀런 때 `tests/versions` · crud · governance 가 3 OS 에서 처음 돈다). 로컬 = docker `probe-postgres` up · `solution-serve-test` 종료(재기동 = 스크래치 `start-server.sh` 꼴: `test-support,insecure-plaintext` 빌드 + env). ✅ **#192 페이지 안내 드로어 Done**(`PageGuide` · 열한 페이지 · 캡션 걷음 · 공지 점 · e2e 3) · ✅ **작업지시서 · 작업양식 추가 다이얼로그 Done**(커밋 2 · `[skip ci]` · 미푸시). 9/21 풀런 전 미검증 코드 커밋 = 17.
〔#191 마감 원문〕 **▶ 다음 세션(#192) = TASK-176 작업지시서 · 작업양식 추가 다이얼로그** (시안 `WorkInstructionMasterDetail` · `JobTemplateMasterDetail` A 판 · B 판 버전 탭은 TASK-177) → 페이지 안내 드로어(공통 · `SettingsView` 「?」 포함) → 주문 프레임 · 사용자 잠긴 칩 「잠김」 글자 → TASK-177 → TASK-178. ✅ 설비 · 배경 슬라이스 Done(#191 · 0051 · 0052 · 디자인 회신 대기 없음). 〔배경 슬라이스 계획 원문 · #191 완료〕 배경 슬라이스(**0052** = `maps.description` + `map_versions.description` 제거 + `restored_from` · `required_description` 제거 · 발행/복원 본문 · 「+ 추가」 = 임포트 흡수 + 빈 배경 + 「배경 설명」) → 작업지시서 · 작업양식 추가 다이얼로그 → 페이지 안내 드로어 → 주문 프레임 · 사용자 잠긴 칩 「잠김」 글자(작음) → TASK-177 → TASK-178. ✅ **#191 디자인 회신 반입 완료**(16파일 · 월드팩 칸 · 셀/포트 enable · §🔄 넷 · 되물음 2 답 = 접두어 전역 한 벌 · 브레드크럼 첫 칸 유지) — **디자인 회신 대기 없음.** 설비 슬라이스에 시안 정합 동승(셀 배열 조각 점선 · 안내 문구 · 스테퍼 꼴 · 접두어 도움말 `/settings` 링크 · `SettingsView` 정합[내비 「시스템 / 설정」 절 · 범위 한 줄 · 미리보기 · 읽기 전용 배너]). 푸시는 세션 끝 1회 `[skip ci]`(9/21 풀런 전 미검증 코드 커밋 = #187 4 + #188 1 + #189 6 + #190 2). 로컬 = docker `probe-postgres` up · `solution-serve-test` 종료(재기동 = `test-support,insecure-plaintext` 빌드 + env: `DATABASE_URL` · `JWT_SECRET` ≥32B · `OTA_PUBLIC_KEY` · `OTA_STORAGE_ROOT` · `MAP_STORAGE_ROOT`).**
〔#190 마감 원문〕 ▶ #190 = ✅ ① `design/design-context.md` 정리 Done(Master 「1 정리부터」 · 3,814 → 980줄 · 닫힌 23절 원문 → `design-context-archive.md` 앵커 `arc-08`~`arc-30` · 본문 = §📋 열린 것(7) + 원문 7절 + §📦 닫힌 요약[요지 · 답 · 구현 자리 · 반입 커밋]) → ✅ ② Master 검수 10건 **판정 완료(#190 · 세션로그 #190 §2 원장)** — 승인 7(1·3·4·6·7·9는 견해 추가·10) · 정정 2(**5 배경 설명 = 배경 속성** · **9 셀/포트 enable = ADR-066 Amendment 1**) · 보완 1(8 배치 접두어 = 사용자 입력 + 전역 설정 기본값 → TASK-176 ⑨) · 이월 B57(로그인 서버 스로틀). ✅ 「**보관**」 확정(#190 · 로케일 ko/zh · e2e · 용어집 반영) · ✅ B57 승인 · 디자인 **동기화 요청**(§🔄 · 보관 어휘 · 접두어 프리필 · 전역 설정 페이지) 발신. ✅ **Master 결정 완료(#190)** = A 「버전 설명 제거」(ADR-064/065 Amendment 1 · 0050 = 배경 슬라이스 · TASK-175/177 반영) · B 재상정 6건 승인 — **검수 원장 잔여 0** → ✅ ③ TASK-176 **로봇 슬라이스 Done**(bc0ec4d5 · 0050 전역 설정 + `robot_instance_rows` · probe-world `Cell.enabled` · `CellArrayField` · `SettingsView` · e2e robots/settings + master 회귀 17) → **④ 설비(포트 배열 = 같은 셀 배열 조각 · 제조사 OrgCombo · 전원/인터페이스 제거 · 배치 다이얼로그 · 인스턴스 「포트」 요약) → 배경(0052 = `maps.description` + 버전 설명 제거 + `restored_from` · 「+ 추가」 임포트 흡수 · 빈 배경) → 작업지시서·작업양식 다이얼로그 → 안내 드로어 → 주문 프레임(작음)** → TASK-177 → TASK-178 → 설비 → 배경 → 다이얼로그 → 안내 드로어 → 주문 페이지 프레임(작은 후속) → TASK-177 → TASK-178. 디자인 다음 판 대기 = **월드팩 칸 제거(ADR-067) · 지운 포트 되살리기 한 줄 — 2건**(「사용자 잠긴 칩 「잠김」 글자」는 시안 수신 완료 · 구현 후속 = TASK-176 사용자, #190 정정). 푸시는 세션 끝 1회 `[skip ci]`(9/21 풀런 전 미검증 코드 커밋 = #187 4 + #188 1 + #189 6).**
〔#189 마감 원문〕 ▶ 다음 세션(#190) = ① `design/design-context.md` 정리(Master #189 마감 제안 · 승인 대기): 닫힌 항목(✅ 시안 반영 + 📥 수신 + 구현 반영 완료)은 원문을 `design/design-context-archive.md` 로 이관하고 본문엔 항목당 요지 · 답 · 구현 자리 3줄 + 반입 커밋 해시만 남긴다(§📋 열린 것 · 새 요청은 그대로 · 문서 구조 변경이라 Master 「가자」 뒤 착수) ② TASK-176 로봇 슬라이스 → 설비 → 배경 → 다이얼로그 → 안내 드로어 → 주문 페이지 프레임(작은 후속) ③ TASK-177 → ④ TASK-178.
〔#189 중간〕 **▶ 다음(#189 후반 확정 · Master 「다음 순서 다시」) = ① TASK-176 남은 화면 — 조직(컬럼 rename) → 운반물(⑧ 서버 계약 포함) → 로봇(셀 배열 컴포넌트 + 별칭 칸 · 종류 칩 · 제안 입력 · 배치 다이얼로그) → 설비(포트 배열 · 배치) → 배경(추가 = 임포트 흡수 + 빈 배경) → 작업지시서·작업양식 다이얼로그 → 페이지 안내 드로어(공통) ② TASK-177 공통 버전 모델(S0 서버 정합 → S1 공통 조각[참조 솔루션 표 = 규약 규격] → S2 넷 화면) ③ TASK-178 솔루션 1페이지 + 편집기 개편(S0 서버 → S1 → S2). 디자인 A · B · C 세 판 전부 반입·커밋됨 — 디자인 회신 대기는 없다. 푸시는 세션 끝 1회 `[skip ci]`(9/21 풀런).**
**▶ 다음 세션(#189) = TASK-176 화면 구현 착수(A 회신 시안 기준 · 서버 계약 Done). 순서 권고 = 로봇(셀 배열 컴포넌트 `CellArrayField` · 종류 계열 칩 + 세부 · 제안+새 값 입력 · 배치 다이얼로그) → 설비(포트 배열 · 배치) → 운반물(⑧ 서버 `length/width/height_mm · handling · label_rule` + `/payloads/field-values` 포함) → 사용자(연락처 · 잠금 · 비밀번호 변경 · 이력 절) → 배경(추가 = 임포트 흡수 + 빈 배경 · 배경 설명) → 조직(컬럼 rename `contact→location` · `notes→description`) → 작업지시서·작업양식 추가 다이얼로그 → 페이지 안내 드로어 + 참조 솔루션 공통 표. 슬라이스마다 e2e · 푸시는 세션 끝 1회 `[skip ci]`. B·C 회신이 오면 반입(RBAC 표 되돌림 확인)하고 TASK-175 S1 · 버전 UX TASK · 편집기 배치 탭 TASK 신설.**
**⏰ 트리거(Master #186): 9월 CI 풀런은 9/21 1회** — `gh workflow run ci.yml --ref develop`. 그전 푸시는 전부 `[skip ci]`(잔여 317 환산분 · 로컬 게이트가 CI 대신). 9/21 브리핑에서 미검증 커밋 목록·크로스 OS 위험 변경을 먼저 적고 태운다.
**〔#188〕 ✅ Master 2차 시안 개선 요청(11장) → 실사 → 3분할 요청 A(기준정보 정합) · B(공통 버전 모델 UX) · C(솔루션 1페이지 + 레이아웃 편집기 개편)을 `design-context.md` 에 씀 · ADR-065(한 버전 모델 · 작업지시서 승인 워크플로 폐지) · ADR-066(셀 배열 = 로봇 적재 자리 + 설비 타입 포트 배열) Accepted(Master 「이견없음」). ▶ 다음 = Master 가 디자인에 「동기화」 → 회신 A 반입 → TASK-176 화면(서버 계약 ②③⑥ + 셀 배열은 회신 전 착수 가능) · B 회신 뒤 버전 모델 TASK 신설 · C 회신 뒤 TASK-174 ⓕ + 편집기 배치 탭 TASK. ✅ ADR-064 Master 승인 → **TASK-175 S0 + TASK-176 서버 계약 Done(#188 후반, 커밋 1 · 0046·0047 · MIGRATION_COUNT 47 · 전 스위트 그린 · openapi/gen:api 재생성 · tsc/eslint/vitest 0 · `[skip ci]`)**. ▶ 다음 = 디자인 회신 A → TASK-176 화면(로봇 모델 폼 = 셀 배열 컴포넌트 · 배치 다이얼로그 3종 · 사용자 이력 절 · 배경 추가 = 임포트 흡수 + 빈 배경) · B → TASK-175 S1(편집기 화면) + 버전 UX TASK · C → 배치 탭(포트 자동 생성). **〔#188 말〕 ✅ 디자인 A 회신 반입**(시안 10 + icon-map §12 · 구현 답 6건 · 갈린 곳 = RBAC 표 되돌림 요청 · TASK-176 ⑧ 운반물 타입 계약 + `reach_mm` 신설). ▶ **다음 = TASK-176 화면 구현 착수**(순서 권고 = TASK-176 §디자인 A 회신). B · C 회신은 다음 판.**
**〔#187 후반-2〕 디자인 2차 회신 반입(배경 에디터 시안 `BackgroundEditor.dc.html` 도착 · design-protocol 재발급 수령) + 디자인 청함 3건 즉시 Done(로그인 감사 · 배정 인스턴스 서버 검증 · 머리 배경 핀 줄 제거). TASK-175 는 이제 시안이 있어 착수 가능(ADR-064 확인만 남음).**
**〔#187 후반〕 ▶ 다음 세션 = ① ADR-064(배경 에디터) Master 확인 → Accepted ② TASK-176 기준정보 보강 착수(시안 이미 있음: ② 로봇 모델 치수/적재 → ③ 배치 생성 → ⑥ 배경 버전 설명 → ⑤ 사용자 이력 엔드포인트(로그인 감사는 Done) → ④ 배정 피커(서버 검증 Done)) ③ TASK-175 배경 에디터는 시안 회신 뒤(S0 서버 계약은 시안 없이 가능) ④ 디자인에 청할 것 = `design-protocol.md` 재발급 · 2차 요청 대기. 검수 = #186 판단 7 + #187 판단 5 + 배경 핀 판단(월드팩 셀렉트 잔류 · 조직 필수는 화면만).**
**〔#187〕 ✅ 2 의 계약 3건(ⓐⓑⓒ) Done(c07d38bd) + 화면 정합 ⓓⓔ Done(8fbd04d7, Master 「ⓓⓔ 지금, ⓕ 대기」). ▶ 남은 것 = ⓕ 설비 카드 오버라이드 축소(1 의 Master 시안 손질본 반입 뒤) · 3(검수 7건 + #187 판단 5건) · 4(9/21 CI).**
**▶ 다음 세션 우선순위 (Master #186 마감 지시)**
1. **Master 가 시안을 직접 손본다** — "레이아웃 편집기 오버레이 탭이 너무 난잡하다, UI 라고 하기에도 뭣하다." 이번 회신 시안(설비 카드 「규약」 절 · 매체 전환)도 그 손질 대상. #179 이월 「레이아웃 편집기 개편 특별세션」과 합류. AI 는 Master 가 손본 시안을 **받는 쪽**(URL 반입 → 대조 → 구현 계획).
2. 그 뒤 **TASK-174 후속 6건**: 계약 3건은 시안과 무관하니 먼저 가능 — ⓐ `referenced_by{live, draft}`(저장 시 버전 안내) ⓑ `GET /protocols/{id}/pins`(「참조 솔루션」 표) ⓒ `Port.comm_id`(RF 통신 ID, probe-world `Port` + 포트 패널). 화면 정합 3건은 Master 시안 확정 뒤 — ⓓ 추가 다이얼로그에서 격자 걷고 **상세 카드 인라인 저작** ⓔ 초안 「규약 핀」 = 점선 칩 + 「예정」 ⓕ 오버라이드 = 걸린 것 + 설비 응답 단계 + 「＋ 단계 오버라이드」.
3. **Master 검수 — AI 판단 7건**(TASK-174 §① 「판단 3건」 + 세션로그 #186 §2 추가 4건) + 브라우저 확인(`/master/protocols` · 편집기 설비 카드 · 솔루션 상세 「규약 핀」 행). 1 과 병행 가능.
4. ⏰ **9/21 CI 풀런 1회**(위 트리거) — 그전 모든 푸시 `[skip ci]`.
5. 후보: TASK-060 관제 뷰 잔여(#176 Master 지시) · 도어·충전기 표준 현장 확정 · macOS 레그 절감(리셋 후 `.github/` 검증) · 표준 행 표 액션 숨김(공용 CrudTable).
〔#186 중간 원문〕 ▶ 다음 = Master 검수부터. TASK-174 ①~⑤ 가 #186 한 세션에 완주됐다(커밋 4 · CI 33931174095 success · ⑤ 33932430653 success). 검수 항목 = **AI 판단 7건**(TASK-174 §① 「판단 3건」 + 세션로그 §2 추가 4건) + 브라우저 확인(`/master/protocols` 표준 템플릿 6 · 격자 · 복제 / 편집기 설비 카드 「규약」 절 / 솔루션 상세 「규약 핀」 행). 이후 후보 = ① TASK-060 관제 뷰 잔여(#176 Master 지시) · ② Port 통신 ID(RF) — `Port.comm_id` 계약 신설 + 포트 패널 · ③ 도어·충전기 표준 현장 확정(시드 교체 마이그레이션) · ④ 표준 행 표 액션 숨김(공용 `CrudTable` 행별 게이트).
〔#186 ① 직후 원문〕 ▶ 다음 = TASK-174 슬라이스 ② 부터(① 은 #186 Done — 커밋 044c08ab · CI 33930228137 결론 확인 먼저). ② 통일 규격 목록 계약 실사(현행 `page`·`page_size`·`filter[name]`·`filter[manufacturer_id]` 가 이미 있는 목록이 다수 — 시안 어휘 `size`·`q` 로 바꿀지 vs 클라 어댑터로 흡수할지 결정) → ③ 오버레이 `Equipment.direct_comm{protocol_id, timeout_overrides?}`(probe-world 모양 · overlays 검증 존재+조직 일치 · GET 조인으로 규약 이름/단계 수/매체 표시) → ④ 승격 시 `protocol_pins` 채움(오버레이 참조 집합 × head version) + 게이트 compatibility 「규약 핀 전건 존재」 → ⑤ 화면(AppShell 「규약」 `FactCheckOutlined` · `ProtocolMasterDetail` · 편집기 설비 카드 「규약」 절 · 매니페스트 「규약 핀」 행 · 조직 참조 다이얼로그 `protocols`). 판단 3건 Master 확인 = TASK-174 §① 「판단 3건」.
〔#185 지정 원문 · ① 은 #186 완료〕 다음 세션(#186) = ADR-063 구현 서버부터. 순서 = ① `protocols` 테이블(조직 소유 `organization_id` · `version` · `is_system` · 방향 · 매체 · 단계 시퀀스 JSON) + 시드 6행(프로브 표준 이재 RF/IR · 적재 RF/IR · 도어 · 충전기 = `design_decisions_direct_comm_profile.md` §프로브 표준 표 · 도어/충전기는 초안) + CRUD(시스템 행 = 복제만·수정 삭제 409) + openapi 재생성(stdout 리다이렉트 [[openapi-bin-stdout-and-fleet-endpoint-add]]) → ② 통일 규격 목록 계약 = 기준정보 목록 전부 `page`·`size`·`total` + 이름 검색 `q` + 설비 타입 `manufacturer_id` 필터(있는 것 실사 먼저 — 일부는 이미 계약 있음) → ③ 오버레이 `Equipment.direct_comm{protocol_id, timeout_overrides?}` 검증(규약 존재·조직 일치) → ④ 매니페스트 `protocol_pins[{protocol_id, version}]` + 승격 게이트 → ⑤ 화면(AppShell 「규약」 메뉴 `FactCheckOutlined` · `ProtocolMasterDetail` 시안 · 기준정보 10장 통일 · 편집기 설비 카드 「규약」 절 · 매니페스트 「규약 핀」 행). Master 결정 반영 = 표준 템플릿 라벨 「이재」·「적재」(E84 없음). 시안 = `design/ProtocolMasterDetail.dc.html` 외 15파일(#185 수신, 최신). 작은 이월 = 범용 종류 확장(스토커·도크) · 도어/충전기 표준 현장 확정 · 로봇 seed_pose 전역 · sw_instances 테스트 조직 파라미터 · 매체→규약 소유 UI(디자인 다음 판). 〔✅ #185〕 디자인 17파일 반입 · 재요청 4건 해소 · CI dispatch 33889072513.
〔이전 첫 줄〕 ~~▶ 다음 세션 = ADR-060 Slice 2 포트 소유 착수~~ — #183 Done.
`Port.equip_id` 는 **같은 오버레이의 설비 배치 id**를 가리킨다(ADR-062 결정 3 · [design_decisions_port_ownership.md](../03_design_artifacts/design_decisions_port_ownership.md) D1 설비 한정·D2 선택+검증 규칙 승인 완료). 편집기 포트 패널의 「소유 설비」 드롭다운/맵 집기는 #179 시안(9/2 회신)에 있다. 그다음 ADR-061 통신(배치에 산다 · 통신 탭 시안 9/3 회신 수신 완료).
〔✅ S3 Done #182〕 0041 `placed` 필터 · 개체 표 「설치 위치」(솔루션·라이프사이클 / 「미배치」 칩) · 「전체|미배치」 · 편집 「타입 교체」(같은 종류 실제 모델). e2e 20.
〔✅ S2 Done #182〕 Fleet 은 파일 IR 만 읽어 **무변경 자동 성립**(조인 지점 없음) → 조인 자리 = **오버레이 GET(서버)**. probe-world
`equipment_id` · 검증(UUID·오버레이 내 유일·없으면 종류 필수) · PUT 존재 422 + 파생 키 벗김 · GET 조인 채움 · **0040** `placements`
뷰 컬럼(피커 3상태 = S3 설치 위치와 같은 데이터) + GIN · 놓인 개체 삭제 409 · 편집기 **개체 고르기 패널**(시안 §6·§7: 맵 클릭 =
위치 → 행 클릭 = 배치, 미배치/타 솔루션 배지/이 도면 비활성/기준정보 링크, 참조 카드 읽기 전용) · 시드 3개체 결속. 검증 = 서버
그린·clippy/fmt 0·tsc/eslint 0·vitest·**e2e 50**. S3 남은 것 = 클라 칼럼·필터·타입 교체(서버 `placements` 는 S2 에 이미 있음).
디자인 💬 확인 2건 종결(#183 Master): **SEMI E23 제외 확정** · 범용 종류 7 → 스토커·도크 추가는 **추후 논의**.
〔#183〕 **ADR-063 구현 후보** — 규약 기준정보(`protocols` 조직 소유·버전·`is_system` 시드 4) · 편집기 설비 카드 「규약」 절(`Equipment.direct_comm`) · 매니페스트 규약 핀 + 게이트 · Port 통신 ID(RF). 선행 = ADR-060 S2. 시안 회신 대기 = design-context §🎨 규약 기준정보 · §🎨 검수 3건(아이콘 2건 질문).
〔✅ S1 Done #182〕 0039 `equipment_types`(범용 시스템 시드 7·제조사 이동)·`equipments.type_id`·뷰 2 · `/equipment-kinds`(구 정적 목록)·
`/equipment-types` CRUD(시스템 행·사용 중 타입 409) · AppShell 설비 2단(타입 → 개체 패널) · 로케일 3종 · 테스트(서버 신규 3·e2e 재작성) ·
검증 = solution lib 113·통합 그린·clippy/fmt 0·tsc/eslint 0·vitest 245·**e2e 실 서버+브라우저 29**. 상세 = [TASK-173 §진행 기록](../04_implementation/tasks/TASK-173.md).
**S2 착수 실사 항목**: IR 조립 지점(오버레이 → `semantic.equipments`, Fleet 무변경 조인) · probe-world `Equipment.equipment_id` 이행기 모양 ·
편집기 개체 고르기 패널(시안 회신 전이면 최소 셀렉트로 tracer) · e2e 시드가 두 신원을 쓰는 자리(`seed.setup.ts` L166·L190).
결정([ADR-062](../03_design_artifacts/adrs/ADR-062_Equipment_Is_Type_Instance_Placement.md)): 설비 = **① 타입 → ② 개체 →
③ 배치. 원칙 = 기준정보(타입·개체)는 AppShell 만, 편집기는 배치만**(등록된 개체를 골라 놓는다 — Master 정련 "여러 조건
고민 말고 원칙으로"). 오버레이는 `equipment_id` 참조만 들고 이름·타입·속성은 읽어서 표시. 코드 상수 7종 → 시스템 범용
타입 시드(모르는 설비 = AppShell 에서 범용 아래 등록, 확정 = `type_id` 교체). 솔루션 설비 배정 단계 없음(배치=배정). **편집기는 개체 속성을 고치지 못한다**(형상관리 경계 = 오버레이+
월드팩, 개체는 로봇 인스턴스처럼 경계 밖). Fleet 계약 무변경(IR 조립 시 ②·① 조인 — 조인 지점 실사 = S2 착수 시). 로봇은
대상 아님. #146 "모델 층 없음" 은 트리거(같은 사양 반복) 발동으로 대체.
**계획 = [TASK-173](../04_implementation/tasks/TASK-173.md)**: S1 `equipment_types` 테이블·시드 7·`equipments.type_id`·
`manufacturer_id` 이동·`/equipment-types` DB CRUD·AppShell 2단 → S2 probe-world `equipment_id`·overlays 검증·편집기 개체
고르기 패널(신설 없음)·IR 조인·참조 보호·시드 정합 → S3 설치 위치·미배치. 각 슬라이스 완결 단위·실 스택 verify-by-running.
**시안 요청**(`design/design-context.md` §🎨 설비 세 층) 회신 대기 — S1 서버·S2 모델은 시안 없이 진행 가능, 화면(2단·
편집기 패널)은 회신 후. ADR-060 Slice 2 = 선행 해소(`Port.equip_id` = 배치 id, S2 뒤) → ADR-061.
〔이월〕 **레이아웃 편집기 개편 특별세션 (Master #179)** — 그 안에 통신 탭 재설계(ADR-061)도 포함(디자인 회신 대기). **→ #188 디자인 2차 요청 C 로 합류**(배치 탭 · 잠금 · 오버레이 축소 · 오버라이드 표 · 포트 아이콘) — C 회신 뒤 구현 TASK 신설. **→ #189 C 회신 반입 → TASK-178 S2 로 종결(이월 표에서 퇴장).**
Master: "내 마음에 들게 디자인부터 사용성까지 바꾸고 오겠다." 이 개편이 **ADR-060 의 S2~S4**(포트 소유·방향 저작 UX·오더 폼 피커) + **ADR-061 통신 탭**(단계-시퀀스 저작·매체·통신 ID)의 형태를 바꿀 수 있으므로, **개편 방향 확정 후 S2(포트 소유 = Equipment) 착수.** 통신 탭 재설계 요청은 `design/design-context.md` 에 올렸다(디자인 회신 대기).
시안 요청(포트 패널 방향·소유)은 `design/design-context.md` 에 있다(디자인이 로컬 직접 읽음 — 커밋·동기화 불필요, [[design-reads-local-no-commit-needed]]). 로컬 서버 재기동 절차 = [세션로그 #179](../members/lim8603/workspace/session_logs/session_2026-08-30_002.md) §6(solution-serve `--features insecure-plaintext` + env · vite · admin/admin). 편집 가능한 복사본 = `9d975de0…`(`Created`).
〔직전 착수점 원문〕 **▶ 다음 세션 = TASK-060 잔여 (관제 뷰 — Master #176 지시).**
〔✅ 완료 #177〕 ① **시안 폴더 분리**(커밋 `150e3c93`) — UI 시안 34 + support.js + 창구 3종을 저장소 루트 **`design/`** 로 이전,
레거시 브리프 11(`design_brief_*`)을 **`design_briefs_retired.md` 한 파일로 은퇴**(ADR-028/033/034·knowledge_base·코드 2곳을 `#brief-*` 앵커로
재지정), 캐노니컬·`design_decisions_*`·ADR 은 잔류. **디자인 재연결·동기화 확인 완료**(Master), design-context 옛 「캔버스 사본」 머리말 제거(`720be2a7`).
② **TASK-060 Q2 오더 다이얼로그 운반·이동 탭**(커밋 `0268eb49`) — 지점=라이브 솔루션 오버레이(존/설비 혼합 `종류 · ID 이름`·전용 지점 카탈로그
계약 미정이라 `* 계약 준비 중`) · 운반물=`/payloads` 실 API · 이동 지목 라디오(「지목 없음」 기본) · 출발=도착 인라인 가드 · `orderApi` 일반화. **작업(job) 탭은
연기** — 각 양식의 자리(binding 키) 조회 엔드포인트가 없다(Fleet `template.rs` write-only, Master #177). 검증 tsc/eslint 0·vitest **235**·build·**e2e 9/9**(실 Solution :8080 + 실 chromium).
1. **TASK-060 잔여 슬라이스 선택 (실사 후 Master).** 〔작업(job) 탭〕 자리 스키마 엔드포인트(Fleet `GET /job-templates/{id}/slots` 등) 선신설 시 시안대로 동적 자리 카드 ·
〔Q1 복수 라이브〕 소켓·live 단일·주소 계약(큼) · 〔Q3 실시간 KPI〕 시간축 지표=백엔드 집계 선행(중간) · 〔Q4 Rewind 잔여·Q5 맵 오버레이〕 작음.
〔#176 부수 성과〕 **디자인 소통 파이프라인 복구** — DesignSync 인증이 전 환경 미해결 버그(GitHub #75024)로 막혀, 파일/URL 방식으로 재편(`design-protocol.md`·CLAUDE.md 배선). 인바운드=디자인이 로컬 직접 읽기, 아웃바운드=디자인이 claudeusercontent.com URL 발급→`curl` 수신. 시안 34개 최신화 완료.

〔완료〕 **TASK-170 = Done (#176 ㉯ 이어받기 실증).** 재접속 시 idle 로 재announce 하던 최소 로봇을 **인플라이트 프론티어 재-발화**로
바꿔, Fleet 재시작 후 로봇이 `executing_task`+`executing_mission`+`completed_tasks` 를 재-발화하고 Fleet 이 **재배차 없이 이어받기**한다
(실 mTLS 3서버 verify-by-running · 30초 재배차 0). ADR-051 §D2 완전 실증.
**▶ 착수 = TASK-060 (관제 뷰 잔여 — Master #176 지시).** 오더/미션 다이얼로그 B11 · 복수 라이브 · 실시간 KPI · Live Rewind 잔여 등 중 슬라이스 선택 예정(실사 후).
**다른 후보** = ② **TASK-142** = vda5050 실어댑터(TASK-170 에서 분리된 후속 — 전송·인증·serve 배선, 미션 진행도는 프로토콜 불가라 바인딩 레벨) · ③ **B20 프론트 상시 알람 패널**(⚠ 시안 대기).
⚠ **TASK-169 운반물 보유 잠금 = Blocked(재논의 대기, Master #176)** — ADR-035 자체가 의심스러워 재검토가 선행. 별도 논의 세션 대기(착수 금지).
✅ **미푸시 누적 = 해소(#180)** — 리셋 확인 후 백로그 52커밋을 푸시하고 `ci.yml` 풀런으로 **#166~#179 크로스OS 그린**(run 33644856208). **미푸시 0.**

〔#171 착수점 = ✅ **리스크 청산 완료 — RSK-011 · RSK-014 둘 다 Closed (2026-08-23).**〕
**RSK-011** = 세 값을 `RuntimeHealthSnapshot` 한 벌로 묶어 `SharedHealth`(`ArcSwap`)가 통째 교체 — 혼합 관찰이
구조적으로 불가능해졌다(`core/probe-runtime/src/thread.rs` · `safety_thread.rs`). **RSK-014 ③** = `[workspace.lints.clippy]`
에 `unwrap_used`·`expect_used` **deny**, 테스트는 `clippy.toml` 로 제외 → **3/3 Closed**. 상세 =
[risk_register.md](../02_project_definition/risk_register.md) · [coding_convention §C.5b](../04_implementation/coding_convention.md).

〔직전 #170 착수점 = ✅ **TASK-172 완주**〕 S3 프루닝 정착(실 벽시계·유휴 안전) + S4a 보존 백엔드(fleet
소유·영속·런타임 실효 `GET/PUT /config/retention`) + S4b 보존 설정 UI(되감기 바 톱니 → 다이얼로그).
⚠ 후속(선택) = S2b 교차 run 벽시계 정밀도. 상세 =
[TASK-172](../04_implementation/tasks/TASK-172.md) · [ADR-056](../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md).

**▶ #169 착수점 = ✅ 타임라인 축 기동 Done (`ab8ee57`) — 후속 = TASK-172(위).**
접속 시 fleet 실 녹화 이벤트로 `state.fleet.timeline` 시드 완료 — `timelineSeeded` 리듀서(dedup·내림차순·cap·무배지)
+ FleetView 시드 훅(`live&&simTimeMs≠null` 1회 `fetchRewindWindow(atMs=now, span=max_span)`, 503 스킵). 심각/경고/정보
카운트·재생바 마커가 접속 전 알람도 반영. **합성 금지·실 데이터 그대로.** 검증 vitest 223·fleet-monitor e2e 21/21(신규
시드 e2e)·실 스택 브라우저(verify-by-running). 상세 = [세션로그 #169](../members/lim8603/workspace/session_logs/session_2026-08-23_003.md).
**남은 논의(Master 별도 세션):** 운영현황 목록 무한 누적 방지 — 보존 정책·**초기화 시점**(백필 창 길이와 한 축).
원칙 = 모니터링은 진짜 타임라인 축·실 데이터 그대로(가공 금지, 메모리 monitoring-timeline-axis-raw-data).
#168에서 fleet 누적 카운터가 이 원칙 위반(숫자≠목록)→revert(`e4db881`). 재생바 마커는 REWIND_DIR 켜면
실 데이터로 정상(설정 누락, 코드 아님 — #168 실측 17마커).

**#168 = B20 프론트 완료(알람 탭 「활성」 필터) · 실사 결함 4건 · 실 브라우저 e2e 20/20.** 다음 후보 = Master 지시 대기.
#167 B20 백엔드(ADR-054) 위에 프론트를 세웠다. 디자인이 별도 카드를 그렸으나 **Master 결정으로 알람 탭
필터**(활성·심각·경고·정보)로 갔다 — 「활성」이 상시 활성 집합을 든다. 캔버스 회신(2차 push) 완료. 검증
tsc/eslint 0·vitest 219·실 브라우저 e2e 20/20(Solution :8080 실기동+목킹 WS). ⚠ **실 활성 알람 데이터
구동(conduit_alarms tracer / 실 3서버 스택)은 TASK-067 게이트** — e2e 는 목킹 WS 로 관통. 상세 = 세션로그 #168.
다음 후보: **로봇 fault 축 후속**(로스터 등급 tint 를 원한다면 별도 판단)·**TASK-169 운반물 보유 잠금**·
**TASK-067 실 3서버 스택**(활성 알람 실데이터 포함)·**TASK-160 나머지**.

〔직전 #163〕 **B2 5슬라이스 관통(Phase 2 코어 닫힘), 남은 건 실기동 TASK-067**

#163 이 **B2 = conduit MQTT+protobuf 전송 실배선**(TASK-171 Phase 2(5)~(9))을 5슬라이스로 관통했다 — 워크스페이스 최초 실 MQTT(rumqttc/rumqttd),
`MqttConduitAdapter`+`MqttConduitRobot`, 연결 방향 역전(robot→broker), **앱-레벨 ack**(gRPC 동등 accept/reject), **mTLS**(probe-tls 재사용·무인증서 거부 실증),
**오더 래퍼 전선**(external_id → §D2 ✗ 전량 커버), **adapter I/O 전용 스레드**(프로덕션화·런타임 소유 제거), tracer 7. conduit 7·fleet lib 190·serve 233·workspace green.
**→ Phase 2 코어(§D2 충실도 + I/O 스레드) 닫힘.** 다음 후보: **실3프로세스 TASK-067**(전체 시스템 오케스트레이션·certs·config·MQTT 브로커 배치 내장 vs 별도 결정 · 도커 가능) ·
**TASK-170 잔여**(S3 미션 재구성 · S3b durable · S5) · 후보 C(로봇 fault 축 B20) · D(TASK-169 운반물 보유 잠금) 중 Master 지시.
(#162 = Phase 0 심 + Phase 1 gRPC tracer + Phase 2 매처 게이트·dispatch 완전충실도 · 전송 B 확정 · pre-existing red 3건 해소 · 실 DB 검증.)

✅ **pre-existing red 3건 잡음 (#162, 진단 정정)**: `cargo test --workspace` red 의 실제 원인은 **#159 가 마이그 0037 을 추가하며 가드를 안 올린 것**(파일 0037 은
정상 존재 — 최초 「파일 부재」 진단은 오독이었다): ① `MIGRATION_COUNT` 36→**37** · ② solution `openapi.json` 재생성(payloads `max_exposure_secs` 2곳) +
client `generated.ts` 재생성(tsc -b green). ③ **plugin 인벤토리 tripwire** = 내 conduit 크레이트(Phase 1) 미등록 — `EXPECTED` 에 추가(Phase 1 이 `--no-run` 만
돌려 못 잡았던 것). **workspace 전건 green(0 fail).**

✅ **Master 이월 (#160) — VDA5050 논의 종결 (#168, Master 지시).** 표현력 비대칭(ADR-051 §D2 —
(미션+태스크)⊃VDA5050 · 매퍼 task-per-order 손실)은 conduit 네이티브 프로토콜 설계(#161~163, 삼각모순
해소 · gRPC L0 형제 어댑터 · 충실도=Capability)로 흡수됨. 별도 안건 없음.

| | 무엇 | 준비 상태 |
|---|---|---|
| ~~**A**~~ | ~~**order-sim 대조 뷰** — `deadline_exceeded`·`orphaned` 반영~~ | ✅ **Done (#160)** — 상설 칸+조건부 줄+`inFlight` 버그수정 · tsc/vitest 214/eslint/build 그린 · ⚠ E2E 실측만 TASK-067 게이트 |
| ~~**B**~~ | **TASK-170** — Fleet 재시작 복구 | ✅ **S0~S5 Done · ADR-051 Accepted (#165)** — S3b durable(SQLite+WAL) + S3 미션 재구성(명시 진행도·fan-in·conduit 실 gRPC 왕복) + **S5 실 프로세스 재시작이 인플라이트 오더 12건 복구**("restored 12 orders, 12 missions"). 잔여(선택) = 전 mTLS+도커 3서버 드릴 실행·live 이어받기 루프 |
| **C** | **로봇 fault 축 B20** — `AlarmGrade`/`SafetyZone` 계약 모양 + `AlarmManager`+상시 활성 알람 패널 | ⚠ 모양 결정 필요(§8③) · ③-b 오더 알람이 그 위에 얹힌다 |
| **D** | **TASK-169 운반물 보유 잠금** | 설계 ADR-035. 판정·게이트·푸는 자리 함께 |

⚠ **TASK-066 ③·④ DB 왕복 + 실 3프로세스 InitFleet 전달 미실시**(도커 미기동) → **TASK-067** 게이트.
백엔드 기계는 단위 223/58 그린으로 관통 검증됨(도커 뜨면 AI 가 직접 DB 왕복 실행 가능).

**⚠ TASK-064 실 3서버 다중프로세스 실기동 미실시** — *"주문 하나로 로봇이 나갔다 실제로 돌아온다"* 는
Fleet+Solution+로봇 호스트 agent 3프로세스 왕복 + 인증서(실 mTLS)가 필요하다(④-c 신호·설치·loopback + ④-d 콘솔
제출까지 전 구간 실증). **관통 판정은 그때.** ④-d 는 실 브라우저 E2E(Fleet WS·`/orders`·releases mock)로 다이얼로그
구동까지 봤고, DB 게이트는 도커로 열린다(#156 실증). 〔후속〕 **per-robot 거부 상세**(서버가 단일 사유만 줌) ·
나머지 3탭(운반·이동·작업양식) 주문 폼(같은 `process_order` 로 계약만 서 있다) · `muster_point`.

**시작 전에 알아 둘 것**

- ⚠ **검증은 두 줄이다** — `cargo test --workspace` 는 `serve` 피처를 안 본다.
  ```
  cargo test --workspace
  cargo test -p probe-fleet-server --features serve      # + order-sim · agent
  ```
- ⚠ **통합 테스트는 DB 를 붙여야 실제로 돈다** — 안 붙이면 **0.00초에 통과**로 스킵된다.
  `TEST_DATABASE_URL=postgres://probe:probe@localhost:5432/probe_solution_test PROBE_REQUIRE_DB=1`
- ⚠ **총계를 보고하기 전에 파일별로 쪼갠다** (#151 교훈) — 「146곳」이 order-sim 자기
  타입이었고, 그 숫자가 Master 판단을 흔들었다.
- ⚠ **`[skip ci]` 는 모든 푸시에** (9/1 리셋 전).
- **시안 열린 항목 0건** — 다음에 새로 물을 것이 생기면 `design-context.md` §📋 에 올린다.

⚠ **9/1 CI 리셋 후 최우선 6건** — mDNS 크로스 OS · `.github/` 변경 미검증 ·
**마이그레이션 0031~0034 를 CI 가 한 번도 안 봤다** · **B48**(CI 에 postgres + `PROBE_REQUIRE_DB=1`) ·
`security.yml` 에 `paths-ignore`(#139) · **`serve` 피처 3종**.
---

**#151 우선 행동 원문 (완료)**

**#151 우선 행동 = Master 지시 대기 — 후보 셋 (TASK-166 은 닫혔다)**

TASK-166 이 ①~④ 전부 Done 이므로 **TASK-064 ④ 의 선행이 완전히 풀렸다.**

| | 무엇 | 준비 상태 |
|---|---|---|
| **A** | **TASK-064 ④ 오더 축 결선** — agent 의 마지막 슬라이스 | ✅ **선행 해소.** ①②③ 는 #142~#144 에 Done. 바로 착수 가능 |
| **B** | **TASK-169 운반물 보유 잠금** (#150 신설 · B26 승격) | 설계는 **ADR-035 에 이미 있다**(Accepted). ⚠ 판정·게이트·**푸는 자리**를 함께 해야 성립 — 판정기만 만들면 로봇이 영구히 잠긴다 |
| **C** | **TASK-168 로봇 층 축 분리** | `probe-robot::RobotInternalState` 가 같은 8값 혼합을 그대로 든다. Fleet 축과 폭발 반경이 다르다 |

**열려 있는 작은 것 2건**

- 💬 **디자인 질의 1건** — 로스터를 **모드 우선으로 정렬**할지(지금 ID 순). 회신처는
  `design-context.md` §🎨. 표식이 서로를 안 덮으므로 급하지 않다.
- **헬스 프레임 정적 셋 정리** — Master #144 ④ 의 나머지 절반(`host_info_revision` 한 칸).
  TASK-167 잔여.

**시작 전에 알아 둘 것**

- ⚠ **검증은 두 줄이다.** `cargo test --workspace` 는 **`serve` 피처를 안 본다** —
  fleet·order-sim·agent 세 서버의 gRPC·WS 표면이 그 숫자 밖이다. #148 이 그래서 2주 만에
  깨진 채로 지나갔다(KB #50):
  ```
  cargo test --workspace
  cargo test -p probe-fleet-server --features serve      # + order-sim · agent
  cargo clippy -p probe-fleet-server --features serve --all-targets -- -D warnings
  ```
- ⚠ **관제 화면을 띄우려면 라이브 솔루션이 있어야 한다** — 없으면 WS 가 안 붙고
  「끊김 · 수신된 로봇이 없습니다」가 뜬다(의도된 게이트, `FleetView`). E2E `--project=seed` 가
  한 번에 세우고, 그때 solution 은 **`solution-serve-test`** 여야 한다(auth setup 이 강제 삭제
  경로를 확인한다). 기동 4줄:
  ```
  docker compose -f deploy/docker-compose.yml up -d
  DATABASE_URL=postgres://probe:probe@localhost:5432/probe_solution JWT_SECRET=<32자+>     OTA_PUBLIC_KEY=<64hex> ./target/debug/solution-serve-test.exe
  JWT_SECRET=<같은 값> WORLD_IR_PATH=deploy/examples/demo-world.ir.json     DEMO_PATROL="N-C3,N-WH-N,N-SHIP,N-WH-S" REDIS_URL=redis://localhost:6379 ./target/debug/fleet-serve.exe
  cd client && npm run dev     # 그리고 npx playwright test --project=seed
  ```
- ⚠ **모드 태그는 지금 도는 시스템에서 뜰 수 없다** — vda5050 어댑터를 **어느 서버도 안 문다**
  (`core/probe-tests` 만 쓴다). 실효 도래 = **첫 실어댑터(이월 B2)**.
- **색 규범은 `docs/hmi/indicator_colour_requirements.md`** 가 든다. 새 축에 색을 고를 때
  그 색이 이미 다른 축에서 무엇을 뜻하는지 먼저 센다(KB #57).
- ⚠ **`[skip ci]` 는 모든 푸시에 붙인다.** 9/1 리셋 전까지 판단할 것이 없다.
- **개발 DB 에 E2E 고정 시드가 들어가 있다**(`demo-` 접두사, 멱등) · 도커 컨테이너는 띄워 둔 채다.

⚠ **9/1 CI 리셋 후 최우선 6건** — mDNS 크로스 OS · `.github/` 변경 미검증 ·
**마이그레이션 0031~0034 를 CI 가 한 번도 안 봤다** · **B48**(CI 에 postgres + `PROBE_REQUIRE_DB=1`) ·
`security.yml` 에 `paths-ignore`(#139) · **`serve` 피처 3종**(#150 에서 2주 파손이 드러났다).
---

**#150 우선 행동 원문 (완료)**

**#150 우선 행동 = TASK-166 슬라이스 ③ (표면) — 원복귀**

> #149 는 표현 정리 세션이라 TASK 를 진행하지 않았다. 이 블록은 #149 용으로 세워졌고 **그대로 유효하다.**

①② 는 #148 에 Done 이다(2222 그린 · 커밋 5건). ③ 이 **네 가지를 한 자리에서** 한다:

| | 무엇 | 왜 여기서 |
|---|---|---|
| **ⓐ** | ⚠ **`safetyState` 수용** — `activeEmergencyStop`(MANUAL/REMOTE/NONE) → `RobotFaultState::EmergencyStop` | **결함이다.** 지금 실AGV 비상정지가 원장에 도달 못 한다(그 값은 시뮬 경로만 만든다). 규격이 **해제 주체까지** 주므로(현장 해제 vs 원격) 화면이 *"무엇을 눌러야 하나"* 를 가를 재료도 공짜로 온다. ⚠ **`fieldViolation` 은 이상이 아니다** — 사람이 앞에 있어 선 것이니 받되 판정에 쓰지 않는다 |
| **ⓑ** | 로스터 서열 재정의 — **모드 최상위**(통신없음 > 모드 > 이상 > 실행) | Master D2 |
| **ⓒ** | `RobotLive` 에 실행 상태·보류·이상 칸 추가(`serde(default)`) + openapi 재생성 | **되감기 옛 세그먼트 호환이 이 슬라이스의 제약**이다 |
| **ⓓ** | `HealthGrade` 은퇴 여부 판단 | 이제 파생값이고(`Critical`⟺fault) **연결 축이 얹혀 있다**. 서열을 다시 쓸 때 같이 보는 것이 싸다 |

**그 다음** — **④ 화면**(모드 색 규칙 · 로케일 3개국어 · CSV) ⚠ **시안 회신 대기**
(`design-context.md` §🎨 로 질의 완료) → **TASK-064 ④ 오더 축**(이 Task 가 그 선행이었다).

**함께 열려 있는 것**

- **TASK-168 신설** — 로봇 층(`probe-robot::RobotInternalState`)이 **같은 8값 혼합**을 그대로
  들고, `can_transition_to(ManualControl)` 이 **false 를 낼 수 있다**(사람이 돌린 열쇠를 SW 가
  거부할 수 있다는 뜻이라 틀렸다) · `can_dispatch()` 가 **두 번째 판정자**다. Fleet 축과 폭발
  반경이 달라 별도 Task.
- **헬스 프레임 정적 셋 정리** — Master #144 ④ 의 나머지 절반(`host_info_revision` 한 칸).
  TASK-167 잔여이고 ③ 과 독립이다.
- 상태 모델 대조의 **남은 결정거리 3건** =
  [design_decisions_robot_state_axes.md](../03_design_artifacts/design_decisions_robot_state_axes.md) §5
  (③ `HealthGrade` 은퇴 · ④ 예약 축은 B28 과 함께 · ⑤ 이상 상세는 알람 축 B20).

**시작 전에 알아 둘 것**

- **개발 DB 에 데모 데이터가 있다** — 조직 `A공장`, 계열 `probe-agent`·`fleet-control`,
  설치본 4행(`FACTORY-SRV-01` ·  `LOST-SRV-09` · `FP-HOST-01`). 화면 작업에 그대로 쓰면 된다.
- **리눅스 agent 컨테이너가 있다** — `docker build -f deploy/Dockerfile.agent -t probe-agent:dev .`
  후 `-p 127.0.0.N:47411:47411/udp` 로 여러 대를 만들 수 있다. **복제 검증은 `/data` 를 공유**,
  **물리 기계 재현은 `--mac-address` 고정**(도커는 재시작마다 MAC 을 새로 뽑는다).
- **로컬 기동 3줄** — `docker compose -f deploy/docker-compose.yml up -d` ·
  `cargo build -p probe-solution-server --features insecure-plaintext --bin solution-serve` ·
  `DATABASE_URL=… JWT_SECRET=…(32자+) OTA_PUBLIC_KEY=…(64hex) ./target/debug/solution-serve.exe`.
  ⚠ **`cargo test` 가 이 바이너리를 feature 없이 다시 짓는다** — 테스트 후에는 다시 빌드해야 뜬다.
- ⚠ **`[skip ci]` 는 모든 푸시에 붙인다.** 9/1 리셋 전까지 판단할 것이 없다 — #147 에서
  한 번 빠뜨려 red run 2건이 원장에 쌓였다.

⚠ **9/1 CI 리셋 후 최우선 5건** — mDNS 크로스 OS · `.github/` 변경 미검증 ·
**마이그레이션 0031~0034 를 CI 가 한 번도 안 봤다** · **B48**(CI 에 postgres + `PROBE_REQUIRE_DB=1`) ·
`security.yml` 에 `paths-ignore`(#139).
---

**#141 우선 행동 원문** → [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
---

### 이월 백로그 표 (상시 휴대 — #105 신설, Master 지시 · **#141 복원**)

> **이월의 단일 SSOT.** 매 세션 브리핑에 포함하고, 항목 추가/해소 시(및 `마무리` 시) 이 표를 갱신한다. Master 가 보고 그때그때 착수를 지시한다. 상세 배경은 출처 세션 로그.
>
> ⚠ **#141 복원 — 이 표는 두 세션 동안 없었다.** `0663d97`(#139 마감)의 **R1 하베스트가 완료 서사를 아카이브로 옮기면서 이 표까지 함께 떨어뜨렸다**(하베스트 대상은 §다음 시작점의 **완료 블록**이지 이 표가 아니다). #140·#141 브리핑이 그것을 못 봤고, #141 에서 *"B40·B41 이 어느 원장에도 없다"* 는 **틀린 진단**까지 냈다 — 항목은 처음부터 여기 있었고 **표가 통째로 사라진 것**이었다. `git show 0663d97^:…` 에서 전문 복원.
>
> **표기 규칙 (#141 명문화 — 그동안 관행으로만 있었다)**
>
> | 표기 | 뜻 |
> |---|---|
> | 항목명 `~~취소선~~` + `**해소(#NNN)**` | **완전 해소** — 잔여 없음 (ID 취소선은 #109 무렵 옛 표기, 같은 뜻) |
> | `⚡ … 절반/부분/ⓐ 해소` | **부분 해소 — 여전히 대기다.** 잔여가 무엇인지 셀에 적는다 |
> | `🔼 TASK 승격` | TASK 원장으로 이동. 여기서는 근거 기록으로만 남는다 |
> | 표기 없음 | 트리거 대기 |
>
> **#143 추가** — **B43**(agent 도커화, Master 아이디어 · 별도 논의 대기) 등재. 유효 **43**(B1~B43).
>
> **현황(#141 실측)** — 유효 **42**(B1~B42) + 원안 2 = **44행** · 완전 해소 **6**(B3·B24·B25·B30·B35·B36) · TASK 승격 **1**(B21) · **대기 35**(부분 해소 7 포함: B13·B11·B12·B31·B29·B37·B41). ⚠ **「해소」 문자열만 세면 13행이 나오는데 그중 7행은 잔여를 들고 있다** — 부분을 완전로 세면 대기가 사라진 것처럼 보인다.
>
> **재발 방지 (#141)**: §작성/유지 규칙 R1 에 *"하베스트 대상은 완료 서사뿐이며 **이 표는 하베스트 대상이 아니다**"* 를 명시했다. 〔교훈〕 **트리거를 기다리는 선언은 일부러 남겨 둔 것이다** — 미완이 아니라 *"지금은 아니다"* 라는 결정이고, YAGNI 로 지우거나 다이어트로 흘리면 **나중에 만들지 않거나 기억하지 못한다**(Master #141). 이 표가 정확히 그 기억 장치다.

**지금 지시만 하면 착수 가능 (트리거 없음)**

| # | 항목 | 내용 | 출처 |
|---|------|------|------|
| ~~A1~~ | ~~시안 ↔ 실화면 동기화~~ **해소(#111)** — 기준정보 **9/9 전건 2단** + 솔루션·편집기 세부 대조 완료. 편집기는 시안과 정합(오히려 구현이 앞섬: 시안이 "후속 제공"으로 둔 노드·링크·앵커·장비 레이어가 이미 동작). 잔여 미구현은 전부 **계약 부재**라 아래 개별 행(A7·A8)과 트리거 대기(B5·B13)로 분해 등재 | #109 → #111 |
| ~~A7~~ | ~~조직 도메인 재정의 (org 참조 스레딩)~~ **해소(#112, ADR-030)** — 조직 = **순수 라벨**(격리·권한·과금 경계 아님, 어떤 쿼리도 조직으로 행을 숨기지 않는다). 스레딩 **8종**(현장·고객 데이터) / **제외 3종**(벤더 카탈로그) · 전부 nullable + `RESTRICT` · 사용자만 **폼에서** 필수 · 상태 `Active`/`Inactive` · 삭제는 **사전 참조 검사 후 사유 + 대안**. 시안 3장 수정 완료(담당자 컷·데이터셋 컬럼 컷·통계 8종·삭제 거부 다이얼로그). **계층(상위 조직)은 후속** — 재귀 필터가 조직 필터의 전 목록 쿼리를 바꾼다 | #111 → #112 |
| ~~A8~~ | ~~기준정보 계약 갭 묶음~~ **해소(#113)** — Master 아이디어대로 **서버 확장 없이 `*` 표기**로 처리(릴리즈 1.0.0 전까지). `DetailAttribute.pending` 을 켜면 셸이 라벨에 `*`(장식, `aria-hidden`) + 값 자리에 **"계약 준비 중"** + 격자당 범례 한 줄을 낸다 — 별표만으로는 낭독기가 어느 항목인지 모르므로 **뜻은 글이 진다**. **대상 목록이 실사로 줄었다**: 조직 상태는 #112 에서 이미 구현, 사용자 계정 잠금도 구현, **조직 담당자는 ADR-030 이 의도적으로 기각**한 것이라 표시하면 안 된다(없는 계획을 만든다). 최종 8칸 = 사용자 3(표시명·이메일·최근 로그인) · 배경 1(층) · SW 4(설명·호환성·MES/WMS 엔드포인트·인증). **속성이 아닌 것**(미리보기 캔버스·버전 비교·비밀번호 리셋)은 기존 사유 문구 관용구 유지. 규칙 = `ui_spec` §3.1.1, 가드 = `e2e/users.spec.ts` | #111 → #113 |
| ~~A8-원안~~ | ~~서버 확장 판단~~ **보류 유지** | 2단 전환은 끝났고 **계약에 없어 못 채운 칸**들의 목록이다. 조직: 상태·담당자 / 사용자: 표시명·이메일·최근 로그인·비밀번호 리셋·계정 잠금 / 배경: 층·미리보기 캔버스·버전 비교 / SW 패키지: 설명·호환성·MES/WMS 엔드포인트·인증. 각 화면은 현재 **빈칸 대신 사유를 표시**하거나 항목을 뺀 상태. **Master 아이디어(#113)**: 릴리즈 1.0.0 전까지는 서버 확장을 미루고, 시안↔구현이 불일치하는 자리에 **애스터리스크(`*`) 표식**을 달아 "시안에 있으나 아직 없음"을 화면에서 일관되게 알린다 — 착수 시 이 방향으로 설계 | #111 → #113 |
| ~~A2~~ | ~~Fleet WS `/ws` 인증~~ **해소(#112, ADR-029)** — 서브프로토콜 Bearer + 공유 HS256 검증 + `exp` 도달 시 close 4401(클라 재발급 재연결) + `JWT_SECRET` 없으면 기동 거부. 후속 3건은 ADR-029 §Consequences(비대칭 키 · 역할별 스코프 = 인가 · 로그아웃 즉시 폐기) | #109 → #112 |
| ~~A3~~ | ~~테스트 DB 격리 or 라이브 회수 경로~~ **해소(#113)** — 해법은 격리도 고정 시드도 아닌 **테스트 전용 강제 삭제 API**(Master 제안). 누적은 게으름이 아니라 **구조**였다: 논리삭제(사용자) · 단일 라이브 보호(승격 솔루션) · 라벨 `RESTRICT`(조직·배경) · 승인 팩 불변 — 네 규칙 다 운영에서 옳고 공개 API 로 우회 불가. `test-support` **cargo feature**(런타임 플래그 아님 — 꺼지면 바이너리에 코드가 없다)로만 컴파일되는 `DELETE /test-support/{entity}/{id}` + E2E `cleanup` 픽스처. 폭발 반경 = **소유한 것만**(형제 행 불가침, 막히면 409 로 이름 제시). feature 없이 띄우면 셋업이 **스위트를 세운다**. `PROBE_REQUIRE_DB=1` 로 skip-그린도 동봉 해소. **판정 = 전체 E2E 전후 16개 테이블 delta 0**. ⚠ **범위 한정**: 닫힌 것은 E2E 뿐이고 **Rust 통합 스위트는 여전히 쌓인다** → 신규 **A10** | #109 → #113 |
| ~~A10~~ | ~~Rust 통합 스위트 뒷정리~~ **해소(#115)** — Master 승인(권장안 ①+③). **격리 + 회수 두 축을 같이** 걸었다. 〔①격리〕 `TEST_DATABASE_URL` 은 이미 독립 변수였고 가리키는 곳만 개발 DB 였다 → **`probe_solution_test` 전용 DB**(`connect_and_migrate` 가 마이그레이션을 스스로 적용해 코드 변경 0). 개발 DB 는 이제 Rust 스위트가 **건드리지 않는다**(실측 확인). 〔③회수〕 정리를 종료가 아니라 **픽스처 시작 시**에 한다 — Rust 엔 async Drop 이 없어 `#[tokio::test]` 가 패닉하면 후행 정리 호출에 도달하지 못하고, 그러면 **실패한 실행에서만 정확히 누수**한다(잔재가 가장 헷갈리는 순간). 진입 시 회수는 멱등이고 패닉을 견딘다. 〔구조〕 이름을 테스트가 못 고르게 했다 — `common::name(tag)` / `stable_name(tag)` 가 **`t-<suite>-…`** 를 찍고(`SUITE = env!("CARGO_CRATE_NAME")` 이라 바이너리마다 자동으로 갈린다), 픽스처는 **딱 그 네임스페이스만** 회수한다. 바이너리는 한 DB 를 공유하며 동시 실행되므로 더 넓게 지우면 **형제 스위트의 살아 있는 픽스처를 지운다**. 새 테스트가 실수로 누수를 되살릴 수 없다 — 이름을 얻는 편한 길이 이미 소유된 것뿐이다. 〔범위〕 cascade 는 `test_support.rs` 의 형제 구현(그쪽은 out-of-process E2E 용이라 HTTP, 이쪽은 `fx.pool` 을 직접 들고 있어 SQL — 그래서 `test-support` feature 없이도 산다). **audit_log 가 최대 누수(+29/run)였고 그 행들은 고정 시드 사용자 소유**라, 시드(`test-admin`·`test-gov-*`·`test-sweep-*`)도 `stable_name` 으로 네임스페이스에 넣어야 회수됐다. 〔실행이 잡은 것 2건〕 ⓐ 전 테이블이 `name` 을 가진 줄 알았으나 **인스턴스는 `serial_number`** — 첫 회수가 42703 으로 터졌다(옳은 방식으로 드러남) ⓑ **깨끗한 DB 가 잠복 순서 의존을 드러냈다** — `admin_user_id` 가 시드를 보장하지 않고 조회만 했는데, 지금까지 **이전 실행이 남긴 `test-admin` 행**이 그 구멍을 메우고 있었다(누적이 결함을 가리고 있었다). 〔판정〕 **default 3회 연속 · feature 2회 연속, 19개 테이블 delta 0**. 정상상태는 **평평한 것이지 빈 것이 아니다**(한 실행분을 계속 보유). 개발 DB 잔재 36건은 강제 삭제 API 로 청소해 세션 시작 스냅샷과 동일 복원 | #113 → #115 |
| ~~A10-원안~~ | ~~범위 정정 배경~~ | A3 가 닫은 것은 **E2E 뿐**이다. `servers/solution/tests/*` 는 라우터로 직접 행을 만들고 대부분 지우지 않는다 — #113 에서 스위트 3회 실행에 **사용자 +30**(`op-*`·`rsv-*`·`test-ipwire-*`·`gov-*`), 배경·작업지시서도 함께. E2E 와 같은 클래스이고 같은 강제 삭제 경로를 쓸 수 있다(테스트가 `fx.pool` 을 직접 들고 있어 더 쉽다). 현재 임시 대응 = `purge-test-data-api.mjs` 가 해당 접두사를 받아 냄. **"delta 0" 은 E2E 한정이라는 점을 기록해 둔다** | #113 |
| ~~A11~~ | ~~서버 바이너리 이름 정규화~~ **해소(#114)** — 전 서버를 **`<서버>-<동사>`** 로 통일: solution `serve`→`solution-serve` · `serve-test`→`solution-serve-test` · `migrate`→`solution-migrate` · `openapi`→`solution-openapi`, robot 은 패키지 이름 기본값 대신 **`robot-serve`** 를 명시(`[[bin]]` 신설), fleet 은 이미 정합이라 무변경. 실사용 9곳 + 산문 언급 전량 갱신, **당시 기록(세션 로그·archive·Done Task 셀)은 손대지 않았다**. `target/debug/` 에 남아 있던 구 이름 산출물(`serve.exe`·`migrate.exe`·`openapi.exe`·`serve-test.exe`·`probe-robot-server.exe`)도 제거 — 남겨 두면 그게 정확히 A11 이 없애려던 혼동이다. 규칙은 `coding_convention.md` §Rust 표에 등재해 드리프트를 막았다 | #113 → #114 |
| ~~A11-원안~~ | ~~이름 정규화 배경~~ | 워크스페이스에 명명 방식이 **셋**이다: solution = 맨 동사(`serve` · `migrate` · `openapi`) / fleet = 접두사+동사(`fleet-serve` · `fleet-openapi`) / robot = 패키지 이름(`probe-robot-server`, `[[bin]]` 미선언 기본값). **지금 충돌하지는 않는다**(fleet 이 접두사로 이미 피했다). 문제는 두 가지 — ① `serve.exe`·`migrate.exe`·`openapi.exe` 는 **주인이 안 적힌 일반명사**라 프로세스 리스트·`target/debug/` 에서 무엇인지 알 수 없다 ② 누가 다른 크레이트에 같은 이름 bin 을 선언하면 **`target/debug/` 같은 경로에 떨어진다** — #113 의 `serve`↔`serve-test` 덮어쓰기와 **정확히 같은 클래스**이고, 지금은 안전장치 없이 관례에만 기대고 있다. 방향 = fleet 방식(접두사+동사)으로 통일. **비용**: `--bin serve|migrate|openapi` 참조 13파일 중 **실사용 9곳**(`Cargo.toml` · `deploy/{README.md,purge-test-data-api.mjs}` · `client/{playwright.config.ts,e2e/auth.setup.ts}` · `servers/solution/src/{openapi.rs,bin/*.rs}` doc comment · `coding_convention.md`). 나머지 4곳은 세션 로그·아카이브라 **당시 기록이므로 손대지 않는다** | #113 |
| ~~A9~~ | ~~E2E 화면 결정론~~ **해소(#115)** — Master 지시로 A(고정 시드) + B(쓰기 spec 이름 고정)를 **둘 다**. 〔A〕 `e2e/seed.setup.ts` 를 setup 프로젝트로 신설(auth → seed → chromium) — 아홉 뷰가 각각 대표 상태를 갖는 **타임스탬프 없는 고정 데이터셋**을 멱등 생성(이름으로 조회하고 없을 때만 만든다. 갱신까지 하면 사람이 만져 둔 상태를 매번 되돌린다). 접두사는 **`demo-`** — `e2e-` 를 쓰면 `cleanup` 픽스처와 purge 스크립트가 시드를 지우므로 **정리가 곧 시드 파괴**다. 이름 상수는 `seed-data.ts` 로 분리(Playwright 는 테스트 파일끼리 import 를 거부한다). **실사가 실결함 1건**: `master-layout.spec.ts` 가 여섯 뷰에서 그리드 **첫 행**을 잡고 있었다 — 통과하던 이유는 이 머신 개발 DB 에 마침 행이 있었기 때문이고, 뷰가 비면 조용히 skip 되어 회귀를 놓치며 다른 머신에서는 아예 다른 행을 잰다. 시드 행을 이름으로 겨냥하게 바꿨다(로봇은 Pattern B 라 목록이 **모델**이라는 것도 실행이 알려 줬다). 〔B〕 `Date.now()` **전건 제거**(12 spec · 29곳 → 0). 고정 이름이 이전 실행 잔재에 409 로 막히는 문제는 **`Cleanup.reclaim()`** 신설로 해소 — teardown 은 테스트 실패엔 돌지만 **프로세스가 죽으면 못 돈다**, 그게 타임스탬프의 존재 이유였다. 이름은 **spec 마다 유일**하게 줬다(A10 의 네임스페이스와 같은 교훈 — `solutions` 와 `backgrounds` 가 둘 다 `e2e-bg` 를 쓸 뻔했다). 픽스처를 안 쓰던 4개 spec 은 `./fixtures` 의 `test` 로 이전했고, `layout-editor` 는 자체 강제 삭제 기구가 있어 같은 경로의 `reclaimByName` 을 붙였다. **결과 = 화면이 실행마다 문자 단위로 같다** → 스크린샷 비교의 전제가 처음으로 성립(후속). 〔검증〕 E2E **48**(47 + seed) 그린 · 시드 2회차에도 10행 그대로(멱등, 정리가 먹지 않음) · tsc · eslint 0 error · vitest 131. 〔관측〕 실행 간 개발 DB delta 는 **`audit_log` +17 하나만** 남는다 — `admin` 이 한 행위의 감사 기록이라 사용자 삭제로 회수되지 않는다(#113 의 "16개 테이블 delta 0" 이 19개 중 16개였던 이유). A9 범위 밖이라 손대지 않았고, 필요해지면 별도 항목 | #113 → #115 |
| ~~A9-원안~~ | ~~배경~~ | spec 12개가 `Date.now()` 로 매 실행 새 세계를 만든다(순수 읽기는 `app-shell`·`master-layout` 둘뿐). 잔재는 A3 가 닫았지만 **볼 때마다 데이터가 다른 것**은 그대로다 — #110·#111·#112 가 전부 브라우저 육안으로 결함을 잡았으므로 시안 대조 비용에 직접 붙는다. 해법 = 고정 시드(멱등) + 읽기 spec 을 그 위로. **급하지 않다**(잔재가 없으니 손해는 대조 편의뿐) | #113 |
| ~~A4-a~~ | ~~측위 미수렴(`localized`) 계약 관통~~ **해소(#114) — A4 전건 종결** | 좌표를 `Option` 으로 바꾸지 않고 **VDA5050 이 스스로 쓰는 모양**(`agvPosition.localized`)을 그대로 나른다 — 플래그는 좌표 옆에 붙어 다니고, 클라 런타임 프레임 가드가 `x/y/theta` 를 필수 숫자로 요구하는 것도 그대로 산다. 관통 = 어댑터(`mapper.rs`, **`agv_position` 부재도 `localized:false` 로 접는다**) → ports `RobotStateUpdated.localized`(serde default `true` — 필드 이전에 쓰인 페이로드는 전부 "이 pose 는 의미가 있다"는 뜻이었다) → `RobotSnapshot`(`initial` = **false**, 한 번도 보고 안 한 로봇은 원점에 서 있는 게 아니다) → `RobotLive` → openapi 재생성 → 클라 `livePose = localized ? pose : null`. **딸려 온 회귀를 함께 막았다**: 팝업이 마커에 앵커돼 있어 측위 전 로봇은 **초기 위치 지정에 닿지 못하게 됐다**(시드가 가장 필요한 로봇이 그 로봇이다) → 앵커를 현장 중앙으로 두고 팝업이 **"위치 미상"**을 직접 말한다. 부수 정정 = `interface_contract` §6.3.1 예시가 구현에 없는 `map_id`·`driving`·`battery_soc` 를 적고 있었다 → 실 `RobotLive` 로 교체 + SSOT 표기 | #109 → #114 |
| ~~A4-b~~ | ~~초기 위치 지정 UI 위치·정체성~~ **해소(#113)** — Master 지적("관제 맵 아래 긴 폼은 자리가 아니다"). 실사에서 더 큰 문제가 드러났다: **초기 위치 지정이 두 벌**이었고 양쪽 다 반쪽이었다(기준정보 `seed_pose` = 저장되지만 **소비처 없음** / 관제 폼 = 화면엔 반영되나 **새로고침에 소멸**, 게다가 로봇 ID 를 손으로 타이핑). 좌표 입력 폼을 없애고 **로봇 팝업 → 지도 2클릭**(위치·방향)으로 옮긴 뒤 `robot_instances.seed_pose` 로 영속·하이드레이트. 0021 마이그레이션이 "소비처 = 관제 맵"이라 적어 둔 자리가 이제 실제로 채워졌다 | #113 |
| ~~A5~~ | ~~초기 뷰가 현장 범위를 다 담게~~ **해소(#110)** — `fitResolution`(담기는 계단 중 최대 확대) + `paddedExtent` + `showFullExtent`. 원인은 줌 상수뿐 아니라 OL `View({extent})` 가 해상도 상한을 짧은 변에 맞춰 자른 것 | | #109 → #110 |
| ~~A6~~ | ~~미니맵이 좌하단 대상과 겹친다~~ **해소(#114)** | Master 방침대로 지도 도구의 표준 관용구(접기/펼치기 토글 + 접힌 상태 기억)를 그대로 적용. OL `OverviewMap` 이 토글을 내장하지만 **접힘을 이벤트로 알리지 않아**(`handleToggle_` 은 사설 필드만 뒤집는다) 버튼 클릭을 직접 듣는다 — OL 자신의 리스너가 생성자에서 먼저 등록되므로 우리 핸들러가 볼 때는 이미 새 상태다. 지속은 `probe.minimapCollapsed`(localStorage). **`uiSlice` 에 두지 않은 이유**: `LayoutCanvas` 는 스토어를 모르는 leaf 캔버스이고 Storybook 에 Provider 가 없다 — 읽는 곳이 하나뿐인 값에 그 결합을 만들지 않는다(소비처가 늘면 그때 승격). 화살표 `«`/`»` 는 **접근성 이름이 될 수 없어**(낭독기가 "왼쪽 이중 꺾쇠"를 읽는다) `aria-hidden` 장식으로 두고 이름은 글로 준다(`미니맵 접기`/`펼치기` + `aria-expanded`) | #110 → #114 |

**트리거 대기 (도래 시 해당 세션이 흡수)**

| # | 항목 | 트리거 | 출처 |
|---|------|--------|------|
| B1 | TASK-152 ⑤ — `advance` 거취 + async-native 전환 ADR | TASK-142(첫 실어댑터) 전 | #104 |
| B2 | **실드라이버 전 묶음** — ⚡ **#175 부분 정리·재분류**: ① ~~TASK-140 clippy unwrap 게이트(RSK-014 ③)~~ **#171 완료** · ② ~~IoSignalValue enum 비대칭~~ **#175 완료**(`as_u16/u32/i32/f32` 대칭 접근자 = `try_as_*` 5종엔 있으나 `as_*` 가 Bool 뿐이던 비대칭 해소, non_exhaustive 무관 순수이득) · ③ **ports 생성자 동반 non_exhaustive ~15곳 = 보류**(#175 navigation tracer 실측: 전략 포트 In/Out/context 15 struct, 소비자 전부 workspace 내부·**서드파티 유입경로 없음**[비공개·자체제작]이라 forward-compat 이득 미실현 → ADR-019 §4 "ports semver-stable" 전제 재검토 대상, 실 배포 경계 생길 때[B41]) · ④ **센서 출력 struct 생성자 = 시뮬 센서 계층 착수 시 함께**(#175 재평가: 현재 생성처는 테스트픽스처·스텁뿐, **sim 센서 합성 계층**[라이다/카메라→perception/localization 실입력]이 실 소비자이고 Simulation-First 라 확실 예정·실 하드웨어보다 먼저 — Item 1 과 달리 유입경로 있음) · ⑤ **TASK-104 실드라이버 후속**(FINETECH/In2Power 실충전 · Releasing 워치독[`fleet_core.rs:2254` TODO] · opportunity charging) = 벤더 프로토콜 사양 필요·별도 축 | 첫 실드라이버/실어댑터 착수 전 — **A2 인벤토리 트립와이어(#106)**(`core/probe-tests/src/plugin_inventory.rs`) | #104·#105 → #117 → **#175** |
| ~~B3~~ | ~~robot_id↔serial 런타임 매핑~~ **해소(#109)** — `FleetUpdate.robots[].serial_number` + 클라 `matchRobot`(id·serial 양쪽). 후속은 B12 | ~~관제 상세 세션 내~~ | #101 → #109 |
| B4 | ZoneTaxonomy 구 저장 태그(alias/변환/드롭 결정) | `load_world_model` 배선 시 | #102 |
| **B5** | TASK-146 모델 상세화(시각 DAG 등) + PackRef Approved 서버 검증 | 모델 상세화 착수 시 — **#111 이 트리거 근처까지 왔다**: 작업양식 상세에 **순차 스텝 체인**(`mission_skeleton` 파생)을 붙였고, 시안이 그린 **분기·동기 DAG + 파라미터 슬롯 + 미션 프리뷰 + 버전 계열**은 모델이 순차 배열인 동안 그릴 것이 없어 미착수. 모델을 넓히는 순간 이 묶음이 걸린다 | #096 → #111 |
| **B13** | **설비 설치 유닛 · SW 배포 인스턴스 2-tier** | ui_spec §3.1.1 이 각각 *서버 확장 시점* / *MS-008 Agent 연계* 로 명시 이월. #111 이 두 상세 패널에 **왜 없는지를 표시**해 두었으므로, 계약이 생기면 그 자리를 목록으로 바꾸면 된다. **⚡ SW 절반 해소(#141, ADR-046)** — SW 배포 인스턴스는 **`SwInstance`(3층 중 3층)** 로 계약을 얻었다(TASK-159). **잔여 = 설비 설치 유닛** — 같은 축의 하드웨어 판이고, `SwInstance` 형상이 그 선례가 된다 | #089 → #111 → #141 |
| B6 | TASK-139 async 결정론 하네스 | MS-006 본격 착수 시 | #104 |
| B7 | **TASK-156 로봇↔CAD 프레임 정합**(ADR-027) + 후속(무효 정합 pose 품질 강등 A1 연결 · 동적 드리프트 보정 · 3D) | MS-012 착수 시 | #106 |
| B8 | **PDF 배경 임포트** — 도면을 PDF 로 받은 현장용(리포트 PDF export 와 무관). PNG 경로는 #108 완료 | Rust 네이티브 렌더러 부재 → **네이티브 라이브러리(pdfium 계열) 동봉 = 배포 형상 결정**이 선행 | #107 → #108 |
| B9 | **벽 통과 링크 검출**(Layout Integrity 잔여) — ADR-020 §6 이 함께 적은 항목. 배경 기하 × 오버레이 교차 판정이라 그래프 도달성과 별개 작업 | 배경 구조 기하를 서버가 소비하게 될 때(현재 타일은 렌더 산출물뿐) | #100 → #108 |
| B10 | **배경 자산 오브젝트 스토리지 이관**(S3/MinIO) — janitor·삭제 회수는 #108 완료. **#115 관측 추가**: `storage_path` 가 DB 에 **루트를 포함한 전체 경로**로 저장된다(`./storages/map\maps\…`). `config.rs` 주석은 "루트를 바꿔도 로컬 변경"이라 적었지만 **실제로는 DB 전량 UPDATE 가 따라온다** — #115 의 `storages/` 재편에서 7행을 재작성했다. 이관 시 청구되는 비용이므로, 그때 **루트 상대 경로 저장으로 전환**할지 함께 판단. **#134 관측 추가 — 되감기 녹화 디스크(ADR-042)**: `storages/rewind/` 에 MCAP 세그먼트가 시간 기준 보존(기본 24h)으로 회전 — 실측 **~1.3 MB/h**(데모 부하), 적체 만석 가정 ~18 MB/h. 파일시스템 자산의 두 번째 소비자가 생겼다 — 이관 판단 시 함께 | 배포 형상 확정 시(ADR-028 B-3 기각·후속 여지) | #107 → #108 → #115 → #134 |
| **B11** | **관제 심화 묶음** — ~~장비 오버레이·선택 로봇 경로/궤적·Zone 점유 색상~~ **슬라이스 1 완료(#118)** · ~~Live Rewind(Redis XRANGE 경로)~~ **해소(#134 — TASK-157·ADR-042 가 MCAP 재생기로 대체. 구 `/rewind` 는 핸들러째 소거되고 `REWIND_WINDOW_MIN` 은 설정돼 있으면 기동 거부라, 이 경로는 계약에서 표현 불가)**. **잔여 4건 — 귀속이 갈린다(#137 대조)**: ① 오더/미션 추가 다이얼로그(버튼은 비활성으로 자리 유지 · 발행 대상 = TASK-066/TASK-044 계약, **#135 로 전제 충족**) · ② 복수 라이브 동시 표시+검색(전제 = B12 robots scope #128 완료 · **'전체' 뷰 = IA-Q6 여전히 열림**) · ③ 실시간 KPI 스트립(**B19 와 헤더 자리를 다툰다** — 착수 시 *KPI vs 긴급 알람 전광판* 결정 + 시안 선행) — 여기까지 **TASK-060 본체** · ④ WebRTC = **TASK-106**(별도 TASK, dep **TASK-097 VideoStreamPort = MS-011·INT-003**) → **①②③ 과 ④는 축이 다르므로 착수 시 갈라야 한다** | 관제 심화 후속 슬라이스 착수 시 | #109 → #118 → #137 |
| **B12** | ~~robot_id↔serial 매핑(구 B3)~~ **해소(#109)** · ~~`SyncFleet` 계약~~ **해소(#127, ADR-039)** · **robots scope 구현 완료(#128)** — `SyncFleet` RPC + 주인별 전체 스냅샷 + 해시 no-op + 회수 + 저장 시 자동 반영 + `POST /solutions/{id}/sync-fleet` 재시도. **F2 나머지 절반 종결.** **잔여 = 나머지 3 scope**, 각각 소비자가 트리거다: `world`(플릿이 `WORLD_IR_PATH` 파일을 그만 읽을 때 — **streaming 필요, RPC 가 갈릴 수 있다**) · `equipments`(플릿에 설비 개념이 생길 때) · `policy`(`policy_json` 을 읽는 코드가 생길 때). **`APPLY_QUIESCE` 는 `world` 와 한 몸**(지금은 명시 거절). 작업양식 id 참조와 복수 라이브(B11)는 이제 열려 있다 | scope 별 소비자 도래 시 | #109 → #128 |
| **B14** | **측위 프로파일 구현 (ADR-031)** — #115 논의로 "지시만 하면 착수"에서 이동. **결정은 끝났고(ADR-031 Accepted, ADR-027 §5 정정 동반) 남은 것은 착수 시점뿐이다.** 〔전체 분해 8덩어리〕 ① 프로파일 엔티티 + 기준정보 10번째 화면 ② 로봇 **개체**의 프로파일 참조(nullable) ③ SE(2) 추정 도메인(TASK-156 ①, 순수 sans-IO) ④ 정합 아티팩트 저장 `(프로파일, CAD 배경)` ⑤ 제어점 8점 수집 UX ⑥ 측위 맵 아티팩트 저장·배포(**MS-008 Agent/OTA 가 통째로 Planned**) ⑦ 배포→재정합 stale 자동 결선 ⑧ 파이프라인 적용(LocalizationPort 출력 후 변환). 〔#115 실사로 확인된 것〕 **core 도메인은 이미 있다** — `RouteNode`·`RouteLink`·`Anchor`·`Zone`·`Equipment`·`RouteGraph` 전부 `core/probe-world/src/entity.rs`(제어점 후보 = `RouteNode` 또는 `Anchor`, 후자는 주석부터 *"fixed reference point for robots"*). 정합 아티팩트의 실체 = **제어점별 (CAD 좌표 ↔ 로봇 보고 좌표 M샘플 평균)** 대응 표이고 ADR-027 §2 와 일치한다. **없는 것은 센서 카탈로그** — `equipments` 는 현장 설비(충전기·컨베이어)지 로봇 탑재 센서가 아니다(자유 텍스트 vs 신규 카탈로그가 첫 설계 갈림길, ADR-031 §2 근거로는 전자면 족하다). 〔미루는 이유〕 지금 만들면 **아무것도 읽지 않는 화면 1개 + 채울 일 없는 FK 1개**가 생기고, 실제 프로파일 두세 개를 보기 전에는 스키마가 다시 정해질 공산이 크다. "빈 struct 선점"은 더 나쁘다 — ADR-031 이 이미 산문으로 모양을 기록했고, 소비처 없는 타입은 검증을 늘리지 않으면서 관성만 만든다 | **둘 중 먼저 오는 쪽** — ⓐ **시뮬레이터 측위 오차·누적 드리프트 모델 도입**(Master 지적, #115): sim 이 접지 진실을 아는 것은 **도메인의 제약이 아니라 현재 sim 구현의 성질**이다. 오차 모델을 넣으면 정합이 항등이 아니게 되어 8점 대응→SE(2) 추정→적용 전 구간이 **실로봇 없이** 검증 가능해진다(#114 가 `localized` 를 sim 에서 뒤집어 검증한 것의 일반화) ⓑ 첫 실로봇/실어댑터 착수(B2 묶음 동반). ⑥ 배포 축만은 별도로 **MS-008 개시**에 걸린다 | #113 → #115 |

| **B15** | **TASK-134 고급 traffic + TASK-135 재계획** — priority grant · 예약 lookahead(N-hop) · head-on 데드락 회피 · 이동 중 재계획. #117 실사로 C 줄에서 이동: **청산이 아니라 기능 개발이다**(포트 계약 확장 = ADR 후보 포함) | Basic traffic 한계(head-on 데드락·우선순위 부재)가 운영/시뮬에서 실제로 도래하거나 MS-005 post-MVP 착수 지시 시 | #070 → #117 |
| **B16** | **DTO 스키마 명명 통일**(#097 D2) — 입력 DTO 하나에 6가지 규칙 공존(`Upsert*` 9종 / `Create*`·`Update*` / 동사형 / `*Request` / `*Input` / bare 예외). 서버 utoipa 스키마 개명 + `gen:api` 재생성 + 클라 임포트 일괄이라 **클라 단독 불가** | 릴리즈 1.0.0 전 계약 정리 시(A8-원안 서버 확장 판단과 같은 자리) | #097 → #117 |
| **B19** | **관제 헤더 빈 자리 활용 — KPI 스트립 or 긴급 알람 전광판** — #121 에서 헤더의 로봇 수·sim_time·WS 주소를 **하단 상태표시줄과 중복**이라 제거해 자리가 비었다. Master 구상 = 실시간 KPI, 또는 **현재 긴급 알람 전광판**(내용이 여럿이면 일정 시간마다 위로 흐르듯 전환). B11 잔여의 "실시간 KPI 스트립"과 같은 자리를 다툰다 — 착수 시 **둘 중 무엇을 놓을지 먼저 결정**하고 시안 선행 | 알람 축이 실데이터를 갖거나 KPI 정의가 서면 | #121 |
| **B18** | **관제 설정(기어) 다이얼로그** — 표시 옵션(눈) 아래 기어 버튼 + 관제 설정창. #121 Master 발의, **자리만 예약**으로 결정. 지금 넣을 진짜 항목이 마커 형태 하나뿐이고 그것은 취향이 아니라 설계 결정이라(시안 원문으로 확정) 지금 만들면 **항목 1개짜리 빈 다이얼로그**가 된다. 신규 아키타입이므로 착수 시 **시안 선행**(§13 JIT, Claude Design — Master 작업) | **레이어 토글이 아닌 표시 설정이 3개 이상 쌓일 때.** 후보 = 라벨 표시 on/off · 시간 표기(로컬/sim) · 되감기 기본 배속·창 길이 · 좌표 표시 · 마커 크기 | #121 |
| **B21** | **거부 5종은 세계·로봇 조작으로 만든다** — #123 Master 질의로 확정(KB #47). **#125 갱신 — 판정자 쪽은 섰다**(ADR-034): Fleet 이 수용 시점에 7종을 판정하고 사유를 상위에 보고한다. 남은 것은 **원인을 만드는 쪽**(설비 사용 불가 토글 등) 뿐이고, 그것이 붙는 순간 *"한 포트가 막히면 그리로 가는 예약들이 **동시에** 거부된다"* 는 상관성이 확률 없이 저절로 생긴다. 실환경 실측(#125): 없는 노드를 가리킨 예약 하나가 발행분 전량을 `DestinationUnavailable` 로 되돌려받았다(확률 다이얼 없이, 원인 하나로). 오더 시뮬의 "거부 8 %" 다이얼은 상위가 하위의 답을 스크립팅하는 것이라 기각했고, `목적지 사용 불가` · `경로 없음` · `능력 맞는 로봇 없음` · `위치 미상` · `플릿 미준비` 는 **확률이 아니라 원인**으로 만들어야 한다(포트를 막으면 그 포트로 가는 예약들이 **동시에** 거부된다 — 확률로 뿌리면 상관성이 잡음이 된다). 자리 = **시뮬레이션 › 환경 / 로봇** 뷰(관제 아님 — 운영 화면에 결함 주입을 두면 실사이트에서 눌린다). 사유 어휘 enum 7종은 계약으로 유지. **🔼 TASK 승격(#141)** — 화면이 **TASK-164 가상 환경**(세계 결함 주입)으로 등재됐고, 로봇 쪽은 **TASK-163 가상 로봇**이 든다. 이월이 아니라 계획된 작업이 됐으므로 **여기서는 근거 기록으로만 남는다** | ~~IA 4섹션 이후~~ **→ TASK-163·164** | #123 → #141 |
| **B22** | **관제 되감기 배속 라벨** — 화면에 `1× 2× 4×` 만 있어 시뮬 배속(sim clock)과 같은 것으로 읽힌다. `aria-label` 은 이미 "재생 배속" 이므로 **화면 라벨만** 붙이면 되는 작은 작업 | 관제 화면 손질 라운드(#121 세부 3건과 같은 자리) | #123 |
| **B20** | **알람 발행자 부재 — `AlarmRaised` / `AlarmCleared` / `EmergencyTriggered`** — #122 실사. 세 이벤트 다 `ProbeEvent` 에 정의돼 있고 `wire.rs` 가 Alarm 레인으로 평탄화까지 하지만 **런타임 발행자가 없다**(#121 오더 축과 같은 상태). 실제로 발행되는 Alarm 레인 이벤트는 `TaskFailed`(severity `Critical`) 하나뿐. 귀결 = **"현재 활성 알람"이 성립하지 않는다** — raise→clear 지속 상태도 해제 경로도 없어, 화면이 말할 수 있는 것은 "최근 발생"까지다. KPI/알람 스트립(#122)이 이 한계를 `*` 관용구로 표시하고 간다 | 시뮬레이터 심화(고장·비상정지 시나리오) 또는 첫 실어댑터 — **B2·B14 와 같은 자리** | #122 |
| **B23** | **JWT 검증 3중복 → 공용 크레이트 추출** — Solution 이 발급하고(`auth.rs`), Fleet 이 검증하고(`ws_auth.rs`), #124 에서 order-sim 이 **세 번째로** 검증한다(`http.rs`). 셋 다 같은 HS256 대칭키 계약(`token_type=access` · `exp`)이고 철자가 어긋나면 조용히 갈라진다. 추출 대상은 **검증기 코어**뿐 — fleet 의 서브프로토콜 파싱은 그쪽 고유 | **네 번째 소비자**가 생기거나 **비대칭 키 전환**(ADR-029 §Consequences)이 올 때 — 셋일 때 추출하면 이득보다 이주 비용이 크다는 판단으로 #124 는 복제를 택했고, 그 사실을 여기 적어 둔다 | #124 |
| ~~B24~~ | ~~**「작업 템플릿」 ↔ 「작업양식」 어휘 드리프트**~~ **해소(#125, Master 답변)** — **작업양식으로 확정**. 현장에 실재하는 말은 **「작업지시서」 하나뿐**이고, 「작업양식」은 영어 template 을 한국어로 옮긴 **우리 어휘**(Master 명명). 작업지시서 = 종이 작업지시서의 디지털화(설명·이미지·동영상, 우리 아이디어) / 작업양식 = **단위작업 흐름 연속의 골격**(이동-적재-이동-이재 …). ko 로케일·E2E 문구 즉시 반영(영어는 `Job Templates` 유지 — 원 단어가 그것이다). **모델 함의**: 작업양식은 **가변 길이 시퀀스**이고 모드 A 의 2구간은 그 최단 사례일 뿐이다 | ~~②-b2 착수 전~~ | #124 → #125 |
| **B24-원안** | **「작업 템플릿」 ↔ 「작업양식」 어휘 드리프트** — 구현 nav 는 `작업 템플릿`(`nav.jobTemplates`), 시안 `AppShell.dc.html` 과 오더 시뮬 브리프는 `작업양식`. #094 가 *"리치=작업지시서 / 구조 스텝=작업양식"* 으로 정리한 이후 한쪽만 옮겨졌다. 발행 모드 B 가 `JobTemplate` 배선을 신설하면서 이 단어가 **화면 두 곳에 동시에** 서므로, 그 전에 하나로 고른다. **#125 미도래** — ②-b1 은 계약(거부·취소)만 다뤄 발행 모드 B 를 건드리지 않았다 | 슬라이스 **②-b2** 발행 모드 B 착수 시 | #124 |
| **B27** | **현장 발원 오더와 사람 게이트 인계 (Master #125 현장 지식)** — 오더가 항상 상위 시스템에서 오지 않는다: **현장 태블릿으로 호출하고 가라고 하는** 운용이 있고, 로봇 **자체 UI·물리 버튼**으로 *"짐 실었으니 이제 가"* 를 누르기도 한다. 두 축이 열린다 — ⓐ **`OrderSource` 재설계**(현재 `Mes`/`Wms`/`OrderSimulator` 뿐 — 상위 종류도 모자라고(**MCS·WCS** 도 있다, Master) 관제 UI·로봇 UI·현장 태블릿이 전부 없다). **브랜드를 enum 에 나열하지 않는다** — 동작을 가르는 축은 **계층**(상위 시스템 / 관제·사람 / 현장 단말·로봇 UI / 시뮬레이터)이고 어느 시스템인지는 **레이블**로 나른다(`host_id` 가 이미 그 자리) + 호출형 오더 형태(*이리 와 → 사람이 실음 → 출발 지시 → 목적지*) ⓑ **인계 게이트가 사람인 미션** — 구간 사이에 사람의 출발 지시를 기다리는 상태가 필요하다(지금 태스크는 도착하면 바로 다음으로 간다). 소재 판정 쪽 반영은 ADR-035 **L2h** 로 이미 등재(익명 버튼 vs 로그인 태블릿의 주체 기록 차이 포함) | 발행 모드 축(②-b2) 착수 시 또는 현장 단말 요구가 실제로 올 때 | #125 |
| **B28** | **동적 로봇 편입 경로 하나 + 입구 셋 — 제어 가능 집합 · 층간 위임 · 발견 (ADR-039 §범위 밖, #127 Master 현장 지식)** — **Master 정리(#127 종반)**: *"사용자가 수동으로 로봇을 추가하든, 타 관제가 위임하든 **동적으로 로봇이 추가되는 경로를 타게 된다**."* → 만들 것은 위임 프로토콜이 아니라 **동적 편입 경로 하나**이고, ⓓ발견 · 수동 추가 · 위임 인계는 전부 그 경로의 **입구**다. ⚠ **지금 그 경로가 없다**: 로봇은 `register_robot` 으로만 들어오고 그 호출은 **런너 기동 시 1회**(`bin/serve.rs:303`, 2대 고정)다 — 런타임에 로봇이 느는 길이 제품에 없다. **절반은 이미 서 있다** — ADR-038 ⑦ *"커미셔닝과 접속은 순서가 없다"*(선언이 먼저 와도, 접속이 먼저 와도 적용, 조인 키 = serial)가 동적 편입의 전제 그 자체다. 남은 것은 **세션이 런타임에 생기는 쪽**. **⚠ 열린 질문(Master #127, 미계획)**: *"소유하고 있는 오더와 미션 처리에 관해서는 아직 세부적으로 계획한 적이 없다."* — 위임된 로봇이 **들고 있던 오더·미션**은 원 관제가 계속 소유하는가, 함께 넘어가는가, 아니면 **인계는 작업이 없는 상태에서만** 가능한가. AI 가 제시한 *"목록 이동은 작업 경계에서만"*(VDA5050 `orderId`/`orderUpdateId` 시퀀스가 AGV 당 하나라는 제약에서 유도)은 **후보이지 결정이 아니다** — Master 판단 대기. 〔이하 상세〕 **Master 모델**: 배정은 *소유*가 아니라 **제어 가능 목록에서 먼저 찾는다**. 2층→1층 작업이 2층 관제로 내려올 때 소유만 보면 **일할 로봇이 없다**; 없으면 내 소유 중 제어 가능한 것을 쓰고, 그 로봇이 1층에 닿으면 **1층 관제의 제어 가능 목록에 오른다**. 목록은 **별도 스레드가 자동 갱신**하고 **다른 모듈은 이 목록만 본다** — 판정 기준 = 여기 있음 · **Auto 상태** · 배터리가 작업 가능 수준. 그 위에서 배정이 현재 작업 유무 · capability 로 고른다. ADR-039 는 *"제어 가능은 소속의 부분집합이 아니다"* 까지만 박았다(③ 네 번째 행). 남은 것 넷: ⓐ **집합의 유지·판정 구현**(자동 갱신 스레드 · 단일 저자) ⓑ **통제권 배타성 — 인계에는 "아무도 안 쥔 구간"이 없고 "로봇이 쥐는 구간"이 있다(Master #127 현장)**. 층간 이동은 **네트워크가 끊기거나 망이 바뀌는 구간**을 지난다(엘리베이터·에스컬레이터. 5G/중계가 잘 된 현장이면 무관). 그래서 명령권 보유자는 {관제들}이 아니라 **{관제들 ∪ 로봇 자신}** 이고, 인계는 원자적 이동이 아니라 **3상**이다: ① 1층이 2층에게 *"나 SIM-01 보낼 거야"*(예고 — 2층은 *"오겠네?"* 로 예약만) ② **로봇이 스스로 쥔다**(끊긴 구간, 자기 판단으로 이동) ③ **로봇이 2층 영역 정위치에 도착해 "나 왔어"라고 보고한 시점**부터 2층이 권한을 가져간다(**네트워크 연결이 강제 조건**). 즉 **인계를 완료시키는 것은 받는 쪽이 아니라 로봇**이다 — #126 재연결 동기화가 적은 *"죽은 건 Fleet 뿐, 로봇이 진실을 들고 있다"* 의 층간 판본. 그리고 끊기기 전에 **로봇에게 두 가지를 실어 보낸다**: *다음 제어 관제가 누구인지* + **끊긴 구간에서 수행할 작업 정보**(Master). 배타성은 여전히 성립한다 — 어느 순간에도 쥔 주체가 정확히 하나다. **표준 대비**: VDA5050 은 `released`(base/horizon)로 *"확약된 구간은 통신이 끊겨도 수행한다"* 를 이미 주지만, **master control 간 인계 개념은 없다**(1 AGV = 1 master 전제). 우리 몫이다. ⚠ **현재 매퍼 갭**: 한 태스크 = 한 order · 노드 2개(`ORIGIN`→목적지) · `released: true` **상수** — 즉 로봇이 한 번에 **한 다리만** 확약받는다. 인계 구간을 미리 주려면 **여러 다리를 한 order 로** 실어야 한다(`mapper.rs`) ⓒ **가용성 어휘** — *연결 안 됨* / *위임 중* / *정비 중*. 고장 로봇은 **전원을 꺼 두는 것이 관례**라 관제 입장에선 *연결 안 됨*이고, *위임 중*과는 배정을 안 받는다는 결과만 같고 뜻이 정반대다(전자는 사람이 고치러 가야 하고 후자는 정상 운영) ⓓ **개체 발견** — 인스턴스 목록을 손으로 만들지 않는다. 솔루션이 브로드캐스트로 묻고(SSDP 식) **각 PC 에 설치된 `probe-agent`** 가 응답, 목록에 없는 응답자가 **미소속 신규 로봇**으로 뜬다. **`agent.proto` 에 `RegisterAgent` 가 이미 있다** — 계약 조각이 선재하는 축(패턴 #9). 배포 전략과 한 몸이다(*"agent 만 설치된 상황에서 우리 소프트웨어를 배포·구축해 나간다"* = MS-008). **UI 함의**: 「로봇 추가」에 소유/제어 모드를 다는 것보다 **목록을 둘로 나누는 편**(소유 = 편집 가능 · 제어 가능 = 읽기 전용 자동)이 맞다 — 사람이 제어 가능 목록에 손으로 넣으면 **갱신 스레드와 사람이 같은 목록의 두 저자**가 되고, 그건 ADR-039 ⑥ 이 양방향 쓰기를 기각한 이유와 같은 함정이다. 사람이 정말 정하는 것은 *"우리 로봇을 어느 관제에 빌려줄 수 있는가"* 라는 **허용 관계**다 | 복수 라이브(B11)·다층 현장 요구가 오거나, `SyncFleet` 구현(B12)이 제어 가능 축을 요구할 때. **ⓓ 는 MS-008 Agent 축과 같은 자리** | #127 |
| **B31** | **⚡ ⓐ 해소(#130, ADR-041 Amendment)** — `probe_tls::expiry` 가 기동 시 **서버 인증서 · 클라이언트 CA · 우리가 mTLS 로 내미는 클라 인증서** 세 곳의 남은 일수를 남긴다. **30일 이내 = WARN · 만료 = ERROR · 기동은 막지 않는다**(Master 결정 2건 — 거절은 이미 클라 핸드셰이크에 있고, NTP 없는 현장에서 시계가 틀리면 멀쩡한 인증서로도 서버가 안 뜬다). **딸려 나온 것 = 그 경고가 보이지 않고 있었다** — fleet·order-sim 이 `fmt::init()` 이라 `RUST_LOG` 없으면 기본 ERROR 였고, 그래서 #129 의 *"listening WITHOUT TLS … must not be shipped"* 도 **기본 기동에서 한 번도 안 보였다**. 셋 다 info 로 통일. 검증 = 양성/음성 실기동 대조(5일 → WARN · 397일 → WARN 0). **잔여 = ⓑ**(만료 임박을 관제/헬스 표면에 노출) **· ⓒ**(회전 절차 문서화 + **무중단 재적재** — 지금은 기동 시 1회 적재라 재시작이 필요하고, 이는 `SyncFleet`(ADR-039)이 *"재시작 없이 반영"* 을 요구한 것과 같은 성격이다). 〔원문〕 **인증서 만료 감시·회전 운영 (#129 신설 — ADR-041 이 스스로 가장 약한 고리라 적었다)** — 잎사귀 397일 · CA 3650일로 발급하지만 **만료를 아무도 보고 있지 않다.** 현장망에 인터넷이 없어 ACME 류 자동 갱신이 성립하지 않으므로 회전은 사람 몫이고, 그러면 **알림이 유일한 방어선**인데 그것이 없다. 만료된 인증서는 조용히 실패하지 않는다 — **관제 화면이 통째로 안 뜬다.** 필요한 것 셋: ⓐ 기동 시 남은 일수 로그·경고(가장 싸다) ⓑ 만료 임박을 관제/헬스 표면에 노출 ⓒ 회전 절차 문서화(누가 언제 `--reissue` 를 도는가 · 무중단으로 갈아 끼우려면 서버가 **인증서를 다시 읽어야** 한다 — 지금은 기동 시 1회 적재라 재시작이 필요하다). ⓒ의 무중단 재적재는 `SyncFleet`(ADR-039)이 *"재시작 없이 반영"* 을 요구했던 것과 같은 성격의 요구다 | 첫 고객 사이트 또는 인증서 수명이 실제로 문제가 될 때(가장 이른 신호 = 개발 인증서 397일 만료). **ⓐ는 지금도 거의 공짜** | #129 |
| ~~**B30**~~ | ~~**Fleet gRPC 에 인증이 없다**~~ **해소(#129, ADR-041 ③)** — **mTLS**. `PROBE_TLS_CLIENT_CA` 가 설정되면 Fleet gRPC 가 **클라이언트 인증서를 요구**하고, Solution·order-sim 이 `probe_tls::grpc::endpoint` 한 곳을 공유해 서비스 신원을 제시한다. 서버 간 경계라 **사람 토큰이 아니라 인증서**가 답이었고(규모 판단 = ADR-041 ③), 그래서 **B23(JWT 3중복)은 도래하지 않았다**. 음성 대조 = 인증서 없는 클라이언트가 실제로 거절된다(`handshake.rs`). 〔원문〕 — WS 만 ADR-029 로 JWT 를 요구하고, **`FleetService`·`OrderService` gRPC 표면은 누구나 부를 수 있다**(`SyncFleet`·`SubmitMission`·`CancelMission` 포함 — 이번 세션이 그중 하나를 새로 열었다). 신뢰 경계를 사실상 *"같은 호스트/사설망"* 에 두고 있는데 **그 전제가 어디에도 적혀 있지 않다.** IEC 62443-4-2 의 식별·인증 통제(FR1)가 정확히 이 자리를 본다. **B29 의 TLS·mTLS 결정과 한 몸**이고, 토큰을 쓰기로 하면 **B23**(JWT 검증 3중복)도 같이 도래한다. ⚠ 규모 판단 필요 — Solution→Fleet 은 서버 간이라 사람 토큰이 아니라 **서비스 신원**이 맞을 수 있다(설계 결정) | B29 착수 시 함께 · 또는 첫 고객 사이트/보안 검토가 먼저 올 때 | #128 |
| **B29** | **제품 보안 / 사이버보안 규제 대응 — 기능이 아니라 시장 진입 조건 (Master #128)** · **조사 문서 = [docs/security/](../../docs/security/)** (유럽·미주·아시아 전수, #128) · **절차·판정 SSOT = [vulnerability_management.md](../04_implementation/vulnerability_management.md)** (#129). **✅ 슬라이스 1 완료(#129, ADR-040) — ①(취약점 처리 절차 + SBOM) 종결.** 감시가 0 에서 생겼다: 스케줄 스캔(매일 03:00 UTC, 막는다) + PR 보고(안 막는다) + 출하 단위 부품표 6종 · `SECURITY.md` · 판정 체계 2벌(`.cargo/audit.toml` · `deploy/audit-npm.mjs`). 첫 실행 권고 10건 중 **8건 해소 · 2건 판정**(`rsa` = 락파일에 있고 빌드엔 없다 · `react-router` = RSC 모드 미사용). **⚠ 잔여 1건 = 제품 보안 연락처** — GitHub 비공개 신고는 **비공개 저장소에 없는 기능**이라(API 404) 지금 창구는 비공개 리포 `[SECURITY]` 이슈이고, 출시 전 연락처 지정이 **Master 결정**(HC-2026-08-02-001). **⚡ #136 관측 — 공개 전환이 이 잔여를 통째로 푼다**: private vulnerability reporting 은 공개 저장소 기능이라(`SECURITY.md` 가 직접 그렇게 적어 뒀다) Master 의 *"1.0.0 후 새 리포에 코드만 + 공개 검토"*(ADR-044)가 실현되면 창구 문제가 해소된다. **같은 카드 한 장이 세 제약을 함께 푼다** — ⓐ 브랜치 보호·rulesets 무료 개방(지금 403) ⓑ **Actions 무제한**(= CI 쿼터·`[skip ci]` 정책이 통째로 불필요해진다, CLAUDE.md §CI 실행 정책) ⓒ 이 창구. ⚠ 단 **공개 범위 판단이 선행**한다 — 기본 브랜치가 develop 이라 저장소 첫 화면에 `.cowork/`(협업 기록·세션 로그·ADR)가 그대로 보이고, Prior IP 경계 판단도 같은 자리다(*"코드만"* 안이 이 문제를 함께 푼다). **✅ 슬라이스 2 완료(#129, ADR-041) — ②(TLS) + B30(gRPC 인증) 종결.** 네 표면이 직접 TLS 를 종단하고, 설치 시 만드는 **사이트 CA**(`probe-cert-issue`)가 인증서를 내며, Solution·order-sim → Fleet gRPC 는 **mTLS** 다. 평문 수신은 **`insecure-plaintext` cargo feature 뒤에만** 존재한다(런타임 스위치 기각 — 현장에서 "일단 꺼 보라"로 돌아온다). 조사 §5.1 **C1 해소** · §5.2 **① 해소**. **딸려 나온 것 = CI 가 `serve` feature 를 한 번도 빌드하지 않고 있었다**(미사용 import 1 + clippy 오류 4가 그 뒤에 있었다) → CI 에 서버 엣지 스텝 신설. **남은 순서 = ③ 62443-4-2 제품 인증**(4-1 선행, 준비 기간 길다) · 잔여 갭 = **인증서 만료 감시·자동 갱신 부재**(ADR-041 의 가장 약한 고리) · **C6 기계류 변조 증거 로그**(Fleet 개입 감사 미확인) · C3 보안 업데이트 경로(MS-008 Agent). 〔원문 순서〕 실제 부담 순서 = ① **취약점 처리 절차 + SBOM**(CRA **2026-09-11** 신고 의무가 가장 먼저 도래 · 코드 변경 거의 없음 · **IEC 62443-4-1 결함/패치 관리와 같은 산출물**이라 한 번에 둘을 만족) → ② **TLS**(아래) → ③ **62443-4-2 제품 인증**. **시장 기준선 확인** = AMR 플릿 관리 경쟁 제품이 이미 `62443-4-2 SL-C 3` 정합 표방 → *언젠가의 규제 대비*가 아니라 **지금 RFP 비교 항목**. **미주는 법이 아니라 조달로 들어온다**(NIST IR 8259 · CISA Secure by Design · OMB M-22-18 SBOM 증빙). **아시아** = 일본 JC-STAR(자발적·소비자 IoT 기준선, 직접 대상 아님) · **중국 MLPS 2.0**(운영자 의무이나 **우리 제품이 그 통제를 지원해야** 고객이 통과 — 세분 접근통제·감사로그·전송암호화가 기능 요구로 들어온다) · 한국 미확인. 소비자 라벨링(영국 PSTI·싱가포르 CLS·미국 Cyber Trust Mark)은 **범위 밖**. 〔이하 TLS 축 원문〕 — *"유럽에서 통신보안 관련 검증이 이루어지고 있고, Secure 가 안 된 소프트웨어는 유럽에 팔 수 없게 되어가고 있다. HTTPS 지원은 필수."* 〔규제 실사 — #128 검색, **법률 자문 아님·사내 확인 필요**〕 걸리는 것이 **둘**이고 **TLS 는 그중 가장 작은 조각**이다. ⓐ **CRA (EU) 2024/2847** — 발효 2024-12-10, **취약점 신고 의무(Art. 14) 2026-09-11**(≈6주 뒤), 본 의무 **2027-12-11**. 대상 = EU 시장의 *디지털 요소를 가진 제품*(산업 제어 소프트웨어 명시적 포함). Annex III **Class I/II 는 방화벽·VPN·부트매니저 등**이라 Probe 는 **기본 범주(자체 평가)** 로 보이나 **확인 필요** — 범주가 갈리면 제3자 인증기관이 붙는다. 요구는 TLS 가 아니라 **security by design + 취약점 처리 절차 + 기술문서 + CE 마킹**이고, 지속 의무는 **취약점 처리**다. ⓑ **기계류 규정 (EU) 2023/1230** — **2027-01-20 이후 시장 출시 기계류 전량**, 기계류에 **사이버보안 요구가 처음으로 구속력을 갖는다**. 두 조항이 우리를 직접 가리킨다: *"안전에 영향을 주는 HW/SW 는 우발적·의도적 변조에 견뎌야 하고, **정당한 개입과 부당한 개입 모두를 남기는 변조 증거 로그**를 보유"* · *"AMR 은 감독자에게 실시간 정보를 주고 **정지·재배치·시작으로 개입**할 수 있어야 한다"*. **후자는 관제 화면이 이미 하고 있는 일**이고, **전자는 갭 후보** — `audit_log` 는 Solution 쪽 CRUD 감사이고, **Fleet 의 운영자 개입(취소·E-stop·되감기)이 그 수준으로 남는지는 미확인**. ⚠ 제품 범주·적용 여부·사내 준비 체계와의 정합은 **Master 확인 대상**(AI 검색 결과이지 법률 판단이 아니다). 〔현재 상태 — #128 실사〕 **인바운드 4표면이 전부 평문**이다: Solution HTTP(`serve.rs` axum) · Fleet gRPC(tonic) · Fleet WS(axum) · order-sim HTTP. `rustls` 는 **`tech_stack` 에 적혀 있으나 실사용은 sqlx 아웃바운드 DB 한 곳뿐**이다(선언과 실물이 갈라진 자리). 〔결정거리 = ADR 후보〕 ⓐ **종단 TLS vs 리버스 프록시 위임** — 후자는 배포 형상에 의존하고, 현장 설치형 제품에서 *"프록시를 깔아 두었다"* 를 전제할 수 있는지가 갈림길 ⓑ **인증서 공급·회전** — 현장망은 공인 CA 도 인터넷도 없을 수 있다(사설 CA? 자체 서명 + 핀? 설치 시 발급?). 회전 없는 TLS 는 감사에서 반쪽 ⓒ **서버 간 mTLS 여부** — Solution→Fleet gRPC 는 지금 인증이 **아예 없다**(WS 만 ADR-029 로 JWT). 신뢰 경계를 어디에 그을지 ⓓ **개발·시뮬 환경의 평문 허용 범위**(끄는 스위치가 생기면 그게 곧 출하 사고 경로 — #113 `test-support` 처럼 **feature 로 불가능하게** 만들 것인지) ⓔ MQTT/VDA5050 TLS(도입 시) ⓕ 평문 리다이렉트·HSTS. 〔연결〕 **ADR-029 가 이 축에 직접 걸린다** — WS 액세스 토큰을 서브프로토콜에 실어 보내는데, 평문 위에서는 그 토큰이 그대로 전선에 흐른다. 즉 TLS 는 규제 이전에 **ADR-029 의 전제**다. ADR-029 §Consequences 의 *비대칭 키 전환*(별도 신뢰 도메인 배포 시)과 같은 문 뒤에 있고, **B23**(JWT 검증 3중복 → 공용 크레이트)도 그때 함께 도래한다 | **HTTP 축이 정리되는 대로**(Master #128) — 또는 배포 형상 확정(B10 과 같은 자리) · 첫 고객 사이트 · 인증 준비 착수 중 먼저 오는 쪽 | #128 |
| **B26** | 🔼 **TASK-169 승격 (#150)** — **운반물 소재 판정 구현 (ADR-035 Accepted, #125 Master 승인)** — 계약에 이 축이 통째로 없다: 로봇 적재 보고(VDA5050 `loads` 미매핑) · 감지 능력 선언(로봇·설비 양쪽) · 판정 자리(`RobotSnapshot`·`RobotLive`) 전부 부재. 설계는 #125 에 서고 **승인까지 끝났다**(증거 사다리 L1→L2→L3 · 3값 + 근거 등급 · (로봇×설비) 단위 pin · 정책 축 하나 = 사실로 인정할 최저 등급 **기본 L2** + **설비** 단위 덮어쓰기 · 미달은 확인 큐 + 감사 · `CancelKind::Unknown` 동반 · 불일치율은 분해 7 후속) — **남은 것은 착수 시점뿐**. ⚠ 그 전까지 **`CancelKind::InFlight` 는 "배차됨"의 뜻**이지 "운반 중"이 아니다(집하 전 취소도 `InFlight` 로 나간다) | **둘 중 먼저** — 슬라이스 ③(기한과 실패)이 짐의 소재를 요구할 때 · 첫 실어댑터(B2)가 `loads` 를 들고 올 때 | #125 |
| ~~**B25**~~ | ~~**`StatusUpdate` 왕복이 반쪽이다**~~ **해소(#130, ②-b2 와 한 몸)** — 뿌리가 매퍼가 아니라 **포트 계약**이었다: `OrderStatusReport` 에 미션 자리가 아예 없었고, 링크 자체는 `OrderManager` 에 처음부터 살아 있었다(나갈 길이 없었을 뿐). 관통 = 포트 `mission_ids` → `report_upstream` 이 **보고 시점에 조회**(호출자마다 챙기게 하면 잊은 하나가 다리 없는 오더를 보고한다) → `linked_mission_ids` 실값 → order-sim `StatusUpdate` → `/state` → 화면(**2건 이상일 때만** 표기 — 1건이 대부분이라 늘 적으면 숫자가 정보가 아니라 배경이 된다). **개수가 아니라 id 인 이유** = `PartiallyCompleted` 에서 상위가 묻는 것은 *"몇 개였나"* 가 아니라 *"어느 구간이 남았나"* 다. **`OrderStatus.external_id` 신설이 딸려 나왔다** — `GetOrderStatus` 는 요청이 짝을 지어 주지만 **푸시된 메시지엔 짝지을 요청이 없어**, Probe id 만 적힌 보고는 상위가 주소를 못 찾는다(`CancelOrderRequest` 가 external_id 를 쓰는 이유와 같다). 실환경 확인 = 오더마다 미션 id 1건이 `/state` 까지 도달. **⚠ 화면 분기는 아직 안 켜진다**(모드 A = 오더당 미션 1건 — 다구간·협력 이송이 서야 켜진다) | ~~`PartiallyCompleted` 축~~ | #125 → #130 |
| **B25-원안** | **`StatusUpdate` 왕복이 반쪽이다 — 상위가 `linked_mission_ids` 를 안 본다** — #125 실사. `OrderStatus.linked_mission_ids` 는 proto 에 있고 Fleet 이 **빈 벡터로 채운다**(`serve.rs` `get_order_status`). 오더 시뮬은 그것을 읽지 않고, 관제는 `OrderLive.mission_ids` 로 따로 받는다. 즉 상위 시스템은 자기 오더가 **몇 개의 작업으로 갈라졌는지** 물어볼 길이 없다 — 부분 완료(`PartiallyCompleted`)를 받았을 때 *"어느 구간이 남았나"* 를 되물을 수단이 정확히 이것이다 | `PartiallyCompleted` 가 실제로 발생하는 축이 서거나(협력 이송 UC-D2 · 다구간 오더), 상위가 미션 단위 조회를 요구할 때 | #125 |
| **B33** | **한 솔루션에서 시뮬레이션과 라이브는 양립하지 않는다 (Master #131 지시)** — *"라이브 = 현장 실제. 애초에 발생할 위험을 차단시켜야 된다."* **라이브 솔루션에서는 시뮬레이션을 쓸 수 없다(오더·로봇 둘 다)** 이고, 대신 **오더 수동 발행은 관제 화면**이 맡는다. 이것이 역할 게이트보다 강한 답이다 — 역할은 *누가* 를 막고 이것은 *언제* 를 막으므로, 누가 눌러도 사고가 나지 않는다(#113 *위험은 문서 경고가 아니라 구조로 불가능하게*). **⚡ 어휘는 이미 계약에 있다** — 솔루션 실행 축이 `Running(Simulation)` | `Running(Live)` 로 **이미 배타**다(`entities/solutions.rs`). **없는 것은 개념이 아니라 그걸 읽는 쪽**이다: ⓐ order-sim 은 자기가 어느 솔루션에 붙었는지도 모른다(`FLEET_GRPC_URL` 하나로 붙어 쏜다) ⓑ Fleet 은 `order_source = ORDER_SIM` 을 그냥 수용한다(`InitFleet` 에 실행 모드 필드가 **없다** — `solution_id` 는 있다) ⓒ 클라는 라이브 여부와 무관하게 시뮬레이션 섹션을 띄운다. **세 층 중 어디서 막을지가 착수 전 결정**이고, 권장은 **출하 형상(라이브 사이트에 시뮬 바이너리를 안 넣는다) + Fleet 거부(승격으로 라이브가 되는 경우) + 화면 부재** 조합. **딸려 열리는 것 2건** = 관제 수동 발행(**B11 잔여의 비활성 「오더 추가」·「미션 추가」 버튼이 그 자리**) · **B27**(`OrderSource` 에 *관제·사람* 계층이 없다 — `Mes`/`Wms`/`OrderSimulator` 뿐) — **대체 경로가 먼저 서지 않으면 이 차단은 기능 후퇴**다(라이브 현장에서 손으로 오더를 넣을 길이 사라진다). **B21**(거부를 원인으로 만드는 환경 시뮬)의 자리도 이 규칙 안으로 들어온다. 착수 시 **ADR 후보**(나중에 반드시 "왜"를 묻는 종류). **⚡ ⓐ 종결(#135, ADR-043 Accepted)** — `SyncSimulation` 이 실물로 섰다: order-sim 이 `solution_id` 를 보유하고 배너·`/state` 로 말하며, push 는 `Running(Simulation)` SQL 필터가 구조로 라이브를 제외한다(**차단의 첫 절반 성립**). 나머지(화면 부재·Fleet 거부·수동 발행 대체 = B27)는 이 행 유지 | 관제 수동 발행(B11 잔여)이 서거나 첫 실사이트 준비가 올 때 — **차단보다 대체 경로가 먼저** | #131 → #133 |
| **B34** | **권한 모델 전면 재정립 — 전체 권한 표 (Master #131 지시: 지금 고민하지 않는다)** — *"소프트웨어 개발 막바지에 모든 기능이 동작할 때 전체 권한 표로 만들고 재정립하는 게 맞을 것 같다."* **⚡ #142 — 모델이 확정됐고 AI 추정이 폐기됐다.** Master: *"애초에 설계할 때 **단순하고 쉬운 권한관계를 유지하고 싶어서 4단계 포함관계**로 정한 거야."* · *"내가 **dev/admin** 이라고 하면 **admin 까지 가능**하다는 뜻이고, 내가 **dev** 라고 하면 **admin 도 불가능한 개발자만** 가능한 일이야."* → **전순서 4단계**: Developer ⊃ Administrator ⊃ Manager ⊃ Operator. **아래에 적혀 있던 「사다리가 아니라 두 축 · 부분순서 + 축별 상한」 추정은 틀렸다** — *"Admin 이 못 하는 것"* 은 두 번째 축이 아니라 **사다리 맨 위에만 있는 능력**(패키지 등록)이다. **#142 에서 구현·문서를 전량 정렬**했다(서버 `role_at_least` 단일 비교 · 클라 `MINIMUM_ROLE` 표 + 포함관계 불변식 테스트 · `authz_sweep` rung 화 · ui_spec §7.1 · ADR-046 §3-1). 발견된 실결함 3건 = 승격(#092)·호스트 설치(#141)가 `role == "Administrator"` 로 **Developer 를 배제**, 패키지 등록이 **Administrator 까지 열려** 있었음. **남은 B34 범위 = 전 기능이 동작할 때의 전체 권한 표**이고, 모델 자체는 더 논의할 것이 없다.

〔이하 #131 당시 재료 — ⚠ 모델 추정 부분은 위 #142 로 대체됨〕 ~~**Master 모델 = 사다리가 아니라 두 축**~~ — Administrator = **고객 자동화 관리자**(IT팀 아님, 운영 권한) · Developer = **우리 현장 엔지니어 + 개발자**(엔지니어링 역량), 그래서 **Admin 이 못 하는 것이 있어야 한다**(특수 UI · 개발자 전용 · 테스트 기능). **IA-Q8(Engineer 역할 신설)은 이 방향에서 불필요**해진다(Developer 가 그 자리를 덮는다). **⚡ Master 정책(#131) = 「자기 자신보다 높은 권한으로의 변경은 불가」** — 권한 상승을 스스로 부여하지 못하게 한다. 이것이 아래 함정의 답이고, **"높다"의 순서는 #142 가 정의했다**(전순서 4단계). 〔구조적 함정 1건〕 `require_user_admin` = Developer/Administrator 라 **Administrator 는 자기 자신을 Developer 로 바꿀 수 있다** — 이 정책이 없으면 역할 사다리로는 Admin 배제를 강제할 수 없다. 남은 선택지: **ⓐ 오조작 방지면 지금 구조 + 역할 검사만 좁힘**(자기 승격은 감사에 남는 의도적 행위) · ⓑ 책임 경계면 **Developer 부여는 Developer 만** · ⓒ 진짜 개발자 도구는 **역할이 아니라 빌드로**(`test-support` 선례). 〔Dev 전용 후보〕 시뮬레이션 3종(**단 B33 이 상태 축으로 이미 막으므로 역할 축의 부담이 줄어든다**) · 환경 결함 주입(B21) · 측위 프로파일·프레임 정합(ADR-031·027) · 트래픽/재계획 파라미터(B15) · 진단·테스트 표면. **공유 유지 후보** = 기준정보 쓰기 · 솔루션 운영 · 관제(자동화 관리자가 못 하면 현장이 안 돌아간다) | **개발 막바지 — 전 기능이 동작할 때 한 번에**(Master 지시). 그 전까지 개별 판단으로 흩뿌리지 않는다 | #131 |
| **B32** | **`CancelOrder` 는 모르는 오더도 받는다 — 어느 층도 판정하지 않는다 (#131 실측)** — `accepted: true` 가 **상수**다(ADR-034 *Queued, not judged* — RPC 시점에 판정하면 한 틱 낡은 세계를 읽는다). 그래서 **알 수 없는 `external_id` 도 202** 이고, 그 오더에는 상태 보고가 **영원히 오지 않는다**. 우리 콘솔에서는 도달 불가다(화면이 실발행만 보여 주고 끝난 줄엔 버튼이 없다) — **실 MES 가 붙으면 다르다**: id 를 오타 낸 상위는 수용 응답을 받고 취소된 줄 안다. 고치려면 판정 시점을 옮겨야 해서 **ADR-034 의 결정을 다시 여는 일**이고, 그 전에 *"수용 = 큐에 넣음"* 이 계약 문서에 그렇게 읽히는지부터 본다. 지금은 `http.rs::cancel_handler` 주석과 검증 대조가 이 사실을 고정한다 | 실 MES/WMS 연동 또는 상위가 취소 결과를 되묻는 요구가 올 때 | #131 |
| ~~**B35**~~ | ~~되감기가 못쓸 수준이다~~ **해소(#134, ADR-042 Accepted · TASK-157 Done)** — 재생기 전환 완주: MCAP 세그먼트 녹화(5분 회전·zstd·24h 보존·크래시 입양·기동 배너) + 서버 시킹(`manifest` 풋터-스캔 · `window?at_ms&span_secs` 청크 해제 · run 그룹 — sim 반복 축 분리 · 라이브 꼬리 이음 · gzip/zstd 전송 압축) + 클라 창 버퍼 재생기(manifest 즉각 진입 · 프리페치). **구 `/rewind` 는 계약에서 소멸**(404 가드 테스트). **수락 실측(실스택 브라우저)**: 진입 **114 ms**(종전 8,080 ms) · 진입+스크럽 총 전송 **278 KB**(종전 351 MB) · 스크럽 = 창 1회 · **~1.3 MB/h** 녹화(8h+ 성립). Foxglove 육안 ✅(Master — manifest 값과 전항 일치). **잔여 갈래**: 프레임 다이어트 ⓪ 는 **진단 정정으로 보류**(#134 — 실측 220건 = live 적체 200 + 종결 20 캡 선재, 종결분 이탈은 ~6 KB 효과. 라이브 WS 경량화 = 독립 안건, 콘솔이 행을 집계에만 씀은 실사 확인) · 녹화 공백(sim 일시정지 구간) 스크럽 시 창이 앵커 프레임 없이 빌 수 있음(플레이어는 최근접 프레임 폴백 — 필요 시 서버가 `at` 직전 프레임을 동봉하는 후속) | ~~다음 세션 = 구현 착수~~ | #132 → #133 → #134 |
| ~~**B36**~~ | ~~**기본 브랜치에 워크플로가 없다 — 그래서 ADR-040 의 차단 게이트가 한 번도 돈 적이 없다**~~ **해소(#136, ADR-044 Accepted)** — **Master 방침 = 기본 브랜치를 `develop` 으로 옮기고 `main` 은 1.0.0 을 위해 비워 둔다**(첫 입주자가 1.0.0 · 목적지는 *이 리포 main 승격* / *코드만 담은 새 리포(공개 검토)* 두 갈래로 **유보**). 실행 = 기본 브랜치 전환 + 로컬 `origin/HEAD` 재지정, **커밋 0 · Actions 분 0**. **9/1 쿼터 리셋과 동시에 야간 스캔이 처음 발화**(비용 = ubuntu 1× 2잡 × 실측 ~1분 → 월 ~60분 = 쿼터 3%). **딸려 해소** = `SECURITY.md` 도 기본 브랜치에서 읽히므로 B29 창구가 GitHub UI 에 처음으로 선다. **실사 2건이 선택지를 갈랐다** — ⓐ **브랜치 보호·rulesets 403**(*"Upgrade to GitHub Pro **or make this repository public**"* — Free+Private 은 잠김 → *main 보호 + PR 강제* 모델은 **강제 수단 자체가 없다**) ⓑ **CI 마지막 판정이 red**(08-03 `Check formatting` · `caf0c53` 이 치료했으나 이후 **25커밋 전부 `[skip ci]`** 라 CI 미확인 — 9/1 후 첫 푸시는 마커 없이 태워 회수). **AI 원안(develop→main FF + 승격 규칙)은 Master 교정으로 기각** — 출하 형상의 자리를 *채워서* 만들려 했으나 1.0.0 전의 main 은 출하물이 아닌데 출하물인 척한다(SBOM 잡 주석 = *"the artifact that matters is the one describing what we ship"*); **비워 두는 편이 예약을 더 정확하게 한다**. 〔원문〕 ① 기본 브랜치 **`main` 에 `.github/workflows/` 가 통째로 없다**(`main` 0 / `develop` 533 커밋). 저장소 기본 브랜치 기준으로는 **CI 가 아예 없는 상태**로 보인다 ② GitHub `schedule:` 은 **기본 브랜치의 워크플로만** 발화하는데 `security.yml` 은 `develop` 에만 있다 → `gh run list --event schedule` 이 **빈 결과**. #129 가 설계한 *"스케줄이 막고 PR 은 보고만"* 의 **막는 쪽 절반이 처음부터 존재한 적이 없다**. 참고: 최근 push 런은 전부 success 이고 유일한 실패(08-02 08:27)는 #130 이 고친 macOS `tick_timer` flake 다. **→ #128(첫 관문이 막혀 뒤가 안 돎) · #129(게이트가 그 코드를 안 고름) · #130(경고의 출력 경로 미확인) · #131(가드가 옮겨 간 타입을 안 따라감)에 이은 다섯 번째 변주 — 이번엔 게이트가 놓인 브랜치.** ~~⚠ **Master 판단 대기** — `main` 에 무엇을 언제 올릴지는 브랜치 정책이라 AI 가 정하지 않는다~~ **→ #136 결정** | ~~Master 지시~~ | #132 → #136 |
| **B37** | **AppShell 시안 구현 — 관제가 셸 시안 안에 있었다 (Master #132 지시)** — *"관제 화면 및 오더 시뮬레이션 화면 봤는데, 왜 시안하고 너무 달라?"* 시안을 **`.cowork/03_design_artifacts/AppShell.dc.html`**(127 KB)로 받아 두었다. #132 가 처음에 *"관제 전용 `.dc.html` 이 없다"* 고 본 것은 **반쪽만 맞았다** — 관제는 셸 시안 **안**에 있다(props `startView: control|ordersim|robotsim|envsim|rules` · `selectedRobot` · `routeGraphVisible` · `panelCollapsed`). **IA 4섹션(운영·솔루션·시뮬레이션·기준정보)은 일치**하고, 어긋난 것은 **셸의 실물**이다 — 예: 하단 상태바가 시안은 `● WS 연결됨` + `로봇 12대 온라인 · 2대 충전 중` / `지연 24ms` / `v2.4.1 · 15:42 KST` 인데 지금은 `● 끊김` / `알림 0건` 뿐이고, 폰트는 시안이 **Pretendard** 를 명시한다. **함께 온 소소 3건** = 가동률 KPI 우측 정렬(`KpiStrip.tsx:198` `KpiCell`) · 솔루션 콤보박스 폭이 글씨 따라 흔들림(`FleetView.tsx:456` `minWidth:200`) · **콤보박스를 바꿔도 운영현황 패널이 그 맵을 따라오지 않는다**(미조사). **접근 경로** = 내장 `DesignSync` `get_file`, projectId `84e1f033-ee53-409c-993d-cc364d666311` — **MCP 불필요**(#132 실증). **⚡ 셸 절반 해소(#133, `4db21f9`)** — ⓐ **Pretendard 가 실제로 로드된다**(테마는 처음부터 선언했으나 로드하는 곳이 없어 Roboto 로 조용히 떨어지고 있었다 — 죽은 `ml:auto` 와 같은 클래스) ⓑ 상태바 우측 = 시안대로 `지연 Nms`(프레임 벽시계 대비 수신, 스큐 포함 근사) + `v{버전} · HH:MM TZ`(원천 = package.json `define`), 알림 건수는 앱바 벨 배지가 이미 말하므로 퇴장 ⓒ liveBar = `라이브 솔루션` 라벨 + **검색되는 드롭다운**(Autocomplete, 행마다 Live 배지, 고정폭 — 로케일의 `live.search`·`live.badge` 가 선재한 계약 조각이었다) ⓓ 화면 제목은 낭독기 전용(브레드크럼이 말한다 — E2E 기하 앵커를 셀렉터로 교체) ⓔ `<title>` = Probe Fleet Console · lang=ko. 검증 = 브라우저 실측(computed font·지연 12ms 표기·검색 필터링) + E2E **66/66**. **잔여 = 맵 내부 시안 요소**(맵 툴바 검색 버튼 · 목적지 링/칩 세부 등 — B11 관제 심화와 같은 자리) · 오더 시뮬 뷰 세부 대조(`OrderSimulation.dc.html` — TASK-158 ③에서 예약 편집과 함께) | ~~다음 세션 즉시~~ → 잔여는 B11 자리 | #132 → #133 |
| **B38** | **라이브 WS 프레임 경량화 — TASK-157 ⓪ 의 후신 (#134 진단 정정으로 분리)** — 프레임 무게는 종결 재방송이 아니라 **대기열 재직렬화**다(실측 220건 = live 적체 200 + 종결 20 캡, 큐 가드가 ~100 KB 상한). 유효한 다이어트 = **오더·미션 행 전체가 프레임을 떠나고 집계 카운터로 대체** — #134 실사로 안전함은 확인됨(콘솔은 행을 개수 집계에만 쓰고 상세 필드 소비처 0곳, 오더 레인 서사는 이벤트가 나름. 덤 = 누적 완료 수가 처음으로 가능해진다). 되감기와는 이제 무관(저장·전송 모두 압축이 처리) — 순수 라이브 WS 대역 안건. 델타 계약(ADR-042 범위 밖)과 같은 자리에서 함께 판단해도 된다 | 라이브 WS 전송이 실제 병목이 되거나(다로봇 현장), 프레임 계약을 여는 다른 작업이 올 때 | #134 |
| **B39** | **발행 자산에는 고아 회수가 없다 — janitor 가 staging 에만 있다 (#136 실측)** — `storages/map/staging/` 은 `sweep_staging`(TTL **24h** · 기동 시 1회 + **매시** janitor, ADR-028 §7)이 지키지만 **발행된 `storages/map/maps/` 에는 그 대응물이 없다**. 회수 경로가 오직 **DB 행 삭제 연동**이라(`delete_version` → `remove_dir_all(storage_path)`), 행이 사라지는 경로를 타지 않은 자산은 **영구히 남는다**. `storages/ota/` 도 같은 구조다(`force_delete_sw_package` → `remove_file`. 실측은 **DB 6행 = 디스크 6파일로 정합**이나 원리는 동일). **실측(#136)**: `map_versions` **DB 2행** vs 디스크 버전 디렉터리 **42개** → **고아 40개**(파일 400개 · 0.33 MB)와 **빈 `{map_id}` 디렉터리 40개**. 뒤엣것은 **별개 원인**이다 — `delete_version` 이 `{map_id}/{hash}` 만 지우고 **부모 `{map_id}` 는 남긴다**. **#136 에서 일회성 정리 완료**(디렉터리 82→2 · 파일 927→527 · 3.8M→2.3M, DB 참조 2건 보존 확인) — 그러나 **구조는 그대로**라 개발·테스트를 돌리면 다시 쌓인다. ⚠ **#113 의 *"E2E 전후 16개 테이블 delta 0"* 는 DB 기준이었고 파일시스템은 그 게이트 밖이었다** — #128~#136 이 반복한 *"검사는 선언돼 있는데 그 자리에 도달하지 않는다"* 의 **여섯 번째 변주, 이번엔 디스크**. 〔유효 형태 후보〕 ⓐ **DB 기준 sweep**(참조 없는 디렉터리 회수 — staging janitor 와 **같은 자리**에 붙이면 된다) · ⓑ **부모 디렉터리 동반 회수**(한 줄) · ⓒ **E2E 게이트에 디스크 delta 0 추가**(#113 의 DB 판정과 짝을 이룬다) | 개발 중 재축적이 눈에 띄거나 **배포 형상 확정 시(B10 과 같은 자리)** | #136 |
| **B40** | **콘솔이 조용히 틀린 것 2건 — 실행이 드러냈다(#137 E2E 콘솔, 기존 결함)** — ⓐ **관제 알람 스트립 React 중복 키**(`AlarmRaised-4150-2222…`): 같은 알람이 두 번 그려지거나 **하나가 조용히 빠질 수 있다**. 키가 `종류-시각-로봇` 조합이라 같은 틱에 같은 로봇이 두 번 나면 충돌 — 알람 축이 실데이터를 갖는 순간(B20) 실제로 물린다 ⓑ **`<h2>` 안에 `<h6>` 중첩** — DOM 중첩 위반이라 낭독기 헤딩 구조가 깨진다. **둘 다 E2E 68/68 을 통과시키면서 살아 있었다** — 콘솔 경고는 어떤 게이트도 안 본다(#130 *"출력되지 않는 경고는 없는 경고다"* 의 반대 판본: **출력되는데 아무도 안 보는 경고**) | 관제 화면 손질 라운드(#121 세부 3건 · B22 와 같은 자리) 또는 알람 축이 실데이터를 가질 때(B20) | #137 |
| **B41** | **플러그인 경계가 라이선스 효력을 정한다 (ADR-045 후속)** — AGPL 이중 라이선스에서 **실제 레버는 §13 과 "플러그인이 파생물이 되는가"** 다. Probe 가 Plugin·Port 아키텍처이므로 **아키텍처 결정이 곧 수익 모델**이다: Rust 정적 링크 플러그인은 명백한 파생물이고, 별도 프로세스로 gRPC/MQTT 만 주고받으면 훨씬 다투기 쉽다. SI 가 쓰는 현장별 어댑터가 어느 쪽에 서느냐가 상용 라이선스 수요를 만든다. **하드코딩으로 카피레프트를 강제하는 안은 기각**(AGPL 은 수정이 아니라 배포·네트워크 제공에 걸리고, 발동해도 소스는 *그들의 사용자*에게 간다). 딸림 = **Pretendard 거취**(#133 이 *"선언만 있고 로드된 적 없다"* 로 판정 — 안 실으면 의존성에서 빼는 게 맞고, 싣으면 OFL 전문 동봉 의무) · **직무발명 경계 문서화가 공개보다 먼저**(AI 의견, 판단은 Master) **⚡ 절반 해소(#139)** — 딸림 2건 중 **Pretendard 종결**(실측: #133 이 실제로 로드하게 고쳐 뒀다 → **싣고 있으므로** OFL 전문 동봉 + NOTICE 기재. ADR-045 의 "안 실으면 빼라"는 낡은 전제였다) · **카피레프트 검사가 장치가 됐다**(`dependency_licenses.rs` 트립와이어, 양성 대조 완료). 〔본체 실측〕 **out-of-process 경로가 아직 없다** — `libloading`·`dlopen`·`abi_stable`·`extern "C"` **0건**, 플러그인 13종 전부 path dependency **정적 링크** in-tree. **오늘은 전부 명백한 파생물이라 회색지대가 없다.** 남은 결정 = *제3자 어댑터에 out-of-process 를 열어 줄 것인가*(열면 상용 수요가 준다) — **근거가 아직 얇고 트리거(B2 첫 실어댑터)가 안 왔다.** 잔여 = 직무발명 경계 문서화(Master) | **도래 트리거 = B2 첫 실어댑터 착수 시** (ADR-045 실행 4/6 은 #139 에 완료) | #138 → #139 |
| **B42** | **icon-map §9 — 네 화면의 MUI 이름이 아직 구현이 고른 것이다** — §5 가 "대응 없음"으로 적었던 8종은 실제로 `PromotionGateDialog` · `InstructionStepEditor` · `OrderSimulation` · `AppShell`(관제 운영 현황)에 있다. #138 이 §9 를 신설해 실제 임포트를 전건 대조해 적었으나 **이름은 구현이 골랐다** — 그 구간만 표가 SSOT 가 아니다. 디자인이 확정하면 §9 머리의 「디자인 확정 대기」 경고를 지운다. 창구 = `design-context.md`(정본 = 캔버스, **고칠 땐 먼저 받아 얹어 쓴다**) | **디자인 회신 대기** | #138 |
| **B43** | **agent 를 도커 이미지로 — 시뮬레이터마다 하나씩 (Master #143 아이디어)** — *"주문 시뮬 - agent 도커, 로봇 시뮬 - agent 도커 이렇게 테스트해도 되겠다"*. 실호스트 여럿 없이 **다호스트 발견·등록·원격 설치**를 시험할 수 있다 — 지금 형상은 한 기계에서 loopback 으로만 돌아 「호스트가 여럿」이라는 전제가 한 번도 안 밟혔다(mDNS 크로스 OS 미확인도 같은 뿌리). ADR-046 의 *"인스턴스 설치 = 사람"* 이 컨테이너에서 무엇이 되는지도 여기서 갈린다. **Master 지시로 별도 논의 예정**(*"이건 나중에 따로 이야기해보자"*). 〔**#147 — 검증용으로 한 번 지어 보았고, 그 실행이 결정거리 둘을 미리 알려 줬다**〕 Master 제안(*"리눅스 도커에 agent 를 가볍게 올려서 테스트"*)으로 `deploy/Dockerfile.agent` 를 짓고 **같은 `agent-id` 를 공유하는 컨테이너 2대**를 서로 다른 루프백 주소에 게시해 TASK-167 ① 복제 감지를 실기동으로 확인했다(한 호스트에서는 만들 수 없는 조합이다). **딸려 나온 사실 2건이 곧 B43 의 설계 결정이다** — ⓐ **mDNS 가 NAT 를 못 넘는다**: 컨테이너는 광고를 띄우는데 서버가 받은 `via` 는 **`udp` 하나뿐**이었다. 컨테이너로 출하하면 **발견 두 갈래 중 하나가 사라진다**(host 네트워크 · macvlan · 또는 발견 대신 주소 등록 중 택일이 필요). ⓑ **컨테이너 호스트명은 컨테이너 id 다**(`7f664cba4029`) — 승인 폼의 이름 프리필이 **의미 없는 16진수**가 되므로, 이름을 어디서 받을지가 결정거리로 선다(#146 이 세운 *"이름은 사람이 갈라 준다"* 가 여기서 더 세진다). ⚠ **그 Dockerfile 은 출하 형상이 아니다** — 검증 도구로 명시해 두었다 | 별도 논의 후 | #143 → #147 |
| ⚡ **B44** | 🔼 **TASK-167 ③ 으로 편입 (#146)** — 정체 복구의 **재료**가 더 큰 쓸모로 붙었다: 후보가 hwinfo·osInfo 를 실어 오면 서버가 *"CPU·RAM·디스크·호스트명이 「R-110 컨트롤러」와 일치합니다 — 그 행일까요?"* 를 제안할 수 있고, 사람의 일이 **판단에서 확인으로** 준다. 원안 그대로 유효하다: **후보를 살찌운다 — *"이 호스트가 어디에 무슨 용도로 있는가"* (Master #144 아이디어)** — *"agent 가 os 자원에 접근 가능하다면 cpu·ram·disk 같은 hw 자원정보, 설정된 ip 목록, HOST 설명을 스캔 응답에 넣어주면 「아 이거 무슨 용도로 여기 넣었구나」 알 수 있었을 것 같다"* (**구체적 제안이 아니라 발상** — Master 명시). **Master 지시 = 전체 흐름 관통 후에 살 붙인다.** 〔이미 있는 것〕 hwinfo 는 **수집하고 있다**(`HostIndicators` — cpu·mem·disk·코어·uptime) 다만 **승인 뒤 헬스 스트림**으로 오지 **승인을 판단하는 화면**에는 없다. 정작 필요한 순간이 앞쪽이라는 것이 이 발상의 핵심이고, 후보에 `via`(발견 갈래)를 둔 것과 **같은 근거**다(KB #47 — 진단은 승인 앞에 있다). 〔갈림길 — 다시 열 때 재지 말 것〕 **발견 응답은 인증 전 브로드캐스트라 아무나 듣는다.** hwinfo·IP 목록을 거기 실으면 **정찰 정보를 방송**하는 것이라, 유력한 자리는 페이로드가 아니라 **승인 직전 이미 호출하는 인증된 `GetStatus`**(`observe_state` 가 그 순간 후보의 제어 표면에 붙는다). 〔용도 vs 정체〕 **용도는 유도된다** — 그 호스트의 `sw_instances` 행들이 곧 용도다(빈 호스트만 예외). 자유 텍스트 「용도」 칸은 같은 사실을 두 곳에 두는 일(KB #31·#33). **유도가 안 되는 것은 정체**(어느 랙·어느 로봇)이고 그것은 ① 심는 사람이 적고 → ② 승인자가 확정 → ③ **결속(TASK-065)이 질문을 없앤다** 순서다. ⚠ 라벨을 `sw_instances` 에 두면 **한 호스트에 SW 둘일 때 라벨이 두 벌** — 그 중복이 아파지는 순간이 ADR-046 의 **호스트 1급화 두 번째 트리거**. 〔**#144 후반 — Master 가 모양을 좁혔다**〕 *"인증 후, agent 에게 hwinfo 를 별도로 가져올 수 있는 api 랑 hwState 를 가져올 수 있는 api 를 나누면, hwinfo 는 한번만 가져와도 되고(고정된 정보), hwState 는 실시간으로 변하는 정보니까"* + *"osInfo 이것도 필요할까?"* → **① 분리는 신규가 아니라 정리다** — 지금 `HealthReport` 가 **정적 셋**(`core_count`·`memory_total_bytes`·`disk_total_bytes`)을 매 틱 나른다. proto 주석이 *"프레임 크기가 곧 상시 대역"* 이라 적어 둔 바로 그 자리에서. **② 「한 번만」의 함정 = 정적 ≠ 불변**(RAM 증설·디스크 교체·OS 업그레이드) → 헬스 프레임에 **`host_info_revision`(짧은 해시) 한 칸**을 두고 바뀌면 다시 당긴다(`SyncFleet`·`SyncSimulation` 의 **해시 no-op** 과 같은 장치). **③ osInfo 는 표시용이 아니라 판정용으로 필요하다** — 특히 **arch**: aarch64 호스트에 x86_64 바이너리를 깔면 **설치는 성공하고 기동만 실패한다**(#144 실기동에서 실제로 본 모양). 매니페스트가 `requires:{os,arch,min_os_version}` 을 선언하고 agent 가 **풀기 전에** 대조하면 그 실패가 로봇의 시간을 쓰기 전으로 당겨진다 → **읽는 쪽이 있는 필드**(KB #32 기준 통과). **④ 모양** = `GetHostInfo` 신규(agent 가 서버, Solution 이 당긴다: os·arch·버전·CPU·총 메모리·디스크·**NIC/IP 목록**) + `ReportHealth` 는 동적만 + `host_info_revision`. **아래 축(`managed_sw.proto`)은 손대지 않는다** — 타사 계약은 셋으로 유지. **⑤ 승인 화면에 새 왕복이 안 생긴다** — `observe_state` 가 승인 직전 이미 그 agent 에 붙는다. ⚠ 실사: `probe-system` 은 **정적 플랫폼 정보를 노출하지 않는다**(코어 수·uptime·cpu·memory·disks·io 뿐) — `sysinfo` 가 이미 가진 값이라 포트에 한 겹 더하는 작은 일. 〔AI 의견〕 읽는 쪽이 **TASK-160**(기준정보·소프트웨어 화면)이므로 **TASK-160 과 한 몸**으로 가는 것이 맞다 | **TASK-160 착수 시** (④ 뒤) | #144 |
| **B46** | **agent 가 프로세스 목록을 본다 — 「멎었다」와 「안 돈다」를 가르고, 강제 종료가 열린다 (Master #145 발의)** — *"agent는 os의 process list를 검색가능하니까, 실행 중인데 응답하지 않는 것인지, 아예 프로세스가 실행되지 않은 것인지 구분 가능해. (…) 이러면 강제 종료도 가능해."* 〔이것이 푸는 것〕 지금 `Unreachable` **한 값이 두 사실을 겹쳐 든다** — agent 에 못 닿음 / agent 는 멀쩡한데 그 프로그램이 무응답. 앞은 아무것도 못 하고(Master 결정 = 전부 비활성) **뒤는 되살릴 수 있는데**, 같은 값이라 화면이 그 문을 못 연다 — #144 가 남긴 *"멈출 수도 없는 상태"* 와 같은 막다른 길. **추측 대신 관측으로 가른다.** 〔상태 5값이 된다〕 프로세스 없음=`Stopped` · 있고 응답=`Running` · **있는데 무응답=신규 값** · agent 안 닿음=`Unreachable`(화면 「연결 끊김」) · 안 물어봄=`Unknown`. 〔실측 — 절반은 이미 서 있다〕 agent `Supervisor` 가 **자기가 띄운 프로세스의 손잡이를 든다**(`Slot::Running(Child)`) → **강제 종료는 지금도 기술적으로 가능**하고 없는 것은 계약(버튼·RPC)뿐이다. 그 코드 주석이 이미 같은 논지를 적어 뒀다(*"못 본 것이 아니라 자기가 내린 것이고, 둘의 차이는 운영자가 다음에 무엇을 눌러야 하는지를 바꾼다"*). **빠진 것 = `Child` 는 agent 재시작에 사라진다** → 그때 도는 것을 알려면 프로세스 목록이 필요하고 `SystemMonitorPort` 는 `snapshot()` 하나뿐이라 **포트를 한 겹 넓혀야 한다**(B44 hwinfo 와 **같은 자리 — 함께 가는 것이 맞다**). 〔⚠ 안전〕 강제 종료는 `Control(Stop)` 의 **거부권을 우회한다**(#143 — 무응답이라 물을 수가 없다). 그래서 **무응답일 때만** 열고, 안전은 **관제에게 묻는다**(#142 — 조건 넷은 그 SW 가 아니라 관제가 안다). **결속(`robot_instance_id`)이 갈림길을 준다** — 기계에 붙은 설치본이면 관제 질의 선행, 어떤 기계도 아닌 호스트면 바로. 그 경로는 **TASK-064 ④(오더 축)** 다. 〔**#147 Master 결정 — 등급이 먼저 정해졌다**〕 강제 종료는 **developer 전용**이다(`solution:forceStop`). 정상 정지는 아래 축에 안전을 묻고 **거부를 존중**하는데 이 조작은 **그 질의를 건너뛰므로**, 급할 때 손이 가는 자리에 둘 버튼이 아니다. 화면은 이미 그 게이트를 들고 있고(아래 등급에겐 **그리지 않는다** — 흐린 버튼은 *"권한만 있으면 눌러도 되는 것"* 이라고 가르친다), 계약이 붙을 때 서버 `require_*` 가 같은 등급을 쓰면 된다. **이 항목이 도래해도 권한은 다시 논의하지 않는다** | **B44 와 함께** — 또는 TASK-064 ④ 착수 시(안전 질의 경로가 그때 선다) | #145 |
| **B45** | **호스트를 1급으로 — 결속이 설치본마다 따로 서 있다 (Master #145 규모 질문에서 도래)** — 0029 가 트리거를 미리 적어 뒀다: *"호스트는 아직 별도 테이블이 아니다. **1급으로 올리는 것은 여러 인스턴스가 한 호스트를 공유하는 사례가 실제로 보일 때**다."* **그 사례가 왔다** — 로봇 200대 현장이면 호스트마다 `probe-agent` + `robot-drive` 둘이라 인스턴스가 **400+** 이고, 한 호스트에 여럿은 예외가 아니라 기본이다. 〔무엇이 아픈가〕 **결속(`robot_instance_id`·`equipment_id`)이 설치본마다 각자 서 있다**(0030) — 같은 호스트의 두 설치본이 **서로 다른 로봇을 가리켜도 막는 것이 없다.** 조직은 설치본마다 다른 것이 **옳지만**(Master #145 — 누구 것이냐는 설치본마다 다르다), 기계는 *"어느 물리 장비 위냐"* 라 **호스트의 성질**이어서 같은 호스트면 반드시 같다. 지금은 그 차이를 스키마가 표현하지 못한다. 〔B44 도 같은 자리를 짚었다〕 *"라벨을 `sw_instances` 에 두면 한 호스트에 SW 둘일 때 라벨이 두 벌"* — **호스트 1급화의 두 번째 트리거**로 이미 적혀 있었다. 〔지금 안 하는 이유〕 **없는 문제를 미리 푸는 쪽**이다 — 결속이 실제로 어긋난 것을 본 적이 없고, #145 의 화면 처방(목록의 「대상 기계」 칸 + 설치 폼이 호스트의 기존 값을 기본으로 채움)이 **어긋날 기회 자체를 줄인다.** 다만 트리거가 도래했다는 사실은 원장에 남겨야 나중에 잊지 않는다(#141 Master — *"야그니 야그니 하면서 나중에 만들지 않거나 기억하지 못한다"*). 〔착수 시 함께 갈 것〕 호스트 행이 들 것 = 이름·주소·OS·**결속된 기계**·agent 인스턴스 포인터 · B44 의 `host_info_revision`/hwinfo | **결속이 실제로 어긋난 사례**가 보이거나 · B44 hwinfo 를 어디에 둘지 정할 때 · 호스트 단위 조작(전체 정지 등)이 요구될 때 | #145 |
| **B47** | **솔루션의 SW 핀이 무엇을 가리키는지 정해지지 않았다 (#146 실측)** — `solutions.sw_package_ids` 는 0031 **전에** 만들어졌고 그때 `sw_packages` 는 **버전을 든 표**였다. 0031 이 그 표를 `sw_releases` 로 개명하고 `sw_packages` 를 **계열**로 새로 세우면서, **핀은 이제 버전 없는 계열을 가리킨다.** 화면이 `p.version` 을 그리고 있었고(`tsc -b` 가 처음 잡았다) 지금은 **이름만** 보여 준다 — 거짓말을 안 하는 대신 *"어느 버전으로 고정됐나"* 에 답을 못 한다. 〔갈림길〕 ⓐ 핀을 **릴리즈**로 옮긴다(ADR-020 의 「핀」 뜻에 가깝다 — 고정은 버전 고정이다) / ⓑ 계열 핀 + 「최신을 따른다」로 명시한다. **ⓐ 면 마이그레이션·프로모션 게이트가 따라온다** | 솔루션 폼 착수 시(**TASK-162**) — 또는 프로모션 게이트를 손댈 때 | #146 |
| **B48** | **CI 의 초록이 통합 테스트 78건에 대해 아무것도 안 본 초록이다 (#146 실측)** — ⚠ **처음 진단이 틀렸다.** *"검증 명령을 문서에 고정하자"* 로 등재했는데, `dev_environment_guide` §3-2 가 **이미 정확히 적어 두고 있었다**(*"skip-그린 방지 플래그 필수"* — `PROBE_REQUIRE_DB=1`). **문서가 없던 게 아니라 안 읽혔다.** 〔진짜 빈 것〕 **CI 에 DB 가 없다** — `.github/` 전체에 `postgres`·`services:`·`TEST_DATABASE_URL` 이 **0건**. 그래서 Solution 통합 스위트가 전부 스킵되는데 **Rust 하네스는 스킵을 `passed` 로 센다** → 실측 **102건 중 78건이 스킵**이고 리포트는 초록이다. `ci.yml` 자신의 주석이 그 함정을 적어 뒀다 — *"a gate that does not reach the code reports green about code it never saw"*(#128 교훈). 같은 문장이 바로 아래 스텝에 그대로 적용된다. 〔CI 가 **잘 하고 있는 것**(정정)〕 「server edges」 전용 스텝이 `--features serve` 로 fleet·order-sim·**agent** 를 따로 돌리고, `npm run build` = `tsc -b` 라 클라 타입은 **CI 가 본다** — #145 의 tsc 오류 2건이 남은 이유는 CI 가 안 봐서가 아니라 **8/5부터 CI 자체가 안 돌아서**다. 〔고치는 법 — 한 걸음〕 `ci.yml` Rust 잡에 `services: postgres:16` + `solution-migrate` + `TEST_DATABASE_URL`·**`PROBE_REQUIRE_DB=1`** 을 건다(후자가 없으면 DB 붙여 놓고도 조용히 스킵할 수 있다). ⚠ **`.github/` 변경은 태워 봐야 확인된다** — 이미 「9/1 리셋 후 최우선」 목록에 있는 부류라 **그때 함께**. 〔로컬 쪽 보강 완료〕 `dev_environment_guide` §3-2 에 agent `--features serve` · clippy/fmt 추가 + **꼬리표를 빼면 무슨 일이 나는지 표**(78 스킵 · 51 vs 72+13 · `tsc --noEmit` 0파일) | **9/1 CI 리셋 직후** — `.github/` 미검증 2건과 한 묶음 | #146 |
| **B49** | **설비는 종류로 판정할 수 없다 — 종류는 열고 판정은 능력이 든다 (Master #146 현장 지식)** — *"무궁무진하게 많지, 포장, 패키징, 폴리싱, 프레스 등 등등… **공장의 거의 모든 자동화 기계는 설비**라 볼 수 있지."* · *"대신 설비로 **입출력이 몇 개**씩 있을 수 있고, 설비 **내부에 버퍼를 몇 개**쯤 둘 수 있느냐? 의 차이일 수 있는 **그런 지점을 우리는 표준화 공략** 시켜야지."* 〔축이 갈린다〕 **종류**(포장·폴리싱·프레스·STK·MCH…)는 **표준화 불가** → 라벨로 **열어야** 한다(지금 `EquipmentType` **7종 닫힌 어휘**라 다음 공장에서 또 모자란다). **로봇이 어떻게 주고받는가**(입출력 수 · 내부 버퍼 수)는 **표준화 가능** → 여기가 공략 지점이다. 〔실측 격차 3〕 ① 어휘 7종 닫힘 ② **설비가 선언 가능한 능력이 `payload-presence-detection` 하나뿐**(카탈로그 12종 중 `equipment:true` 가 그것뿐 — 입출력·버퍼를 적을 낱말이 **없다**) ③ **`Capacity` 층이 설계에만 있다**(`task_command_domain_model` §E2 — *"`parameters` 를 통해 **슬롯 수**·최대 무게·치수… / 매칭 2단 / 현행 `can_perform` 은 전자만 — AB-2"*). 「슬롯 수」가 곧 버퍼 수다. 〔여는 비용이 작다〕 `equipment_type` 을 **판정에** 쓰는 곳은 `fleet/src/bin/serve.rs:312·337` 의 `CHARGER` **문자열 비교 두 줄뿐**이고 그것도 원래 능력으로 물어야 맞다. 나머지는 필터·표시·동적 폼 스키마이며 `equipment_types` 는 **정적 목록 + null 스키마 raw-JSON 폴백**이 이미 있다(TASK-058C). 〔메모리〕 `master-data-and-capability-are-the-machine` — 신설 전에 능력 카탈로그를 먼저 본다 | 설비 연동 첫 실물(`plugins/adapters/facilities/`) 착수 시 — 또는 **B50 과 한 몸**(작업이 설비를 지목하려면 그 설비가 무엇을 할 수 있는지 알아야 한다) | #146 |
| **B50** | **작업이 설비를 이름으로만 안다 — `TaskBinding` 이 설계에만 있다 (Master #146 예시가 드러냄)** — *"STK-01에서 가져다 MCH-02번 설비에 가져다놔"* 가 실제 요구인데, `task_command_domain_model` §E1 이 설계한 **`TaskBinding { node?, zone?, equipment_id?, payload?, slot? }`** 가 구현되지 않았다. 실측 — `fleet/src/task.rs:74` 의 `target` 은 **`Option<String>`** 이고 Fleet task 도메인은 `equipment` 를 **참조하지 않는다**(0건). 〔이것이 막고 있는 것〕 Master 가 말한 설비의 두 정보(**가동 중인가 · 진입을 허가하는가**)를 물을 상대가 작업 쪽에 없다 — 문자열이라 기준정보와 안 이어진다. 〔범위〕 `Task.target` 타입 변경은 Fleet 코어·VDA5050 매퍼·작업양식·오더 시뮬까지 번지는 **계약 변경**이다. §E1 은 `StepKind` 와 한 몸으로 적혀 있어 **둘을 함께** 보는 것이 맞다. 〔선행 관계〕 B26(운반물 소재 판정)·B27(현장 발원 오더)과 같은 자리 | MS-006(작업 명령) 착수 시 — 또는 설비 연동 어댑터(`plugins/adapters/facilities/`) 첫 실물 착수 시 | #146 |
| ~~**B51**~~ | 🔼 **TASK-167 로 승격 (#146)** — **`agent_id` 가 SSD 와 함께 복제된다.** 파일(`<root>/agent-id`)에 저장되므로 세팅 끝난 SSD 를 복제해 만든 기계들이 **같은 정체를 주장한다**(Master 현장 지식). ⚠ 막히는 게 아니라 **안 보인다** — `merge()` 가 `agent_id` 하나로 후보를 합쳐 50대가 **한 줄로 접힌다.** 판별자 = **같은 스캔에서 같은 id · 다른 주소**(Master: *"IP 가 다른데 uuid 가 같다? 이건 얘네 하드디스크 복사 방식으로 로봇 제조했네"*). 배경·설계는 TASK-167 이 든다 | 🔼 TASK-167 | #146 |
| **B53** | **관제가 스스로 뺀 로봇을 화면이 모른다 — Circuit Breaker 제외 (#150 실측)** — ADR-015 §4 의 **소프트웨어** 회로 차단(전기 차단기도 VDA5050 도 아니다): `TaskFailed` 연속 **3회**면 `tripped`(`session.rs:118` · `supervisor.rs:8`). `fleet_core` 가 **할당에서 조용히 빼고**(:1782·:1808) 진행 중 작업을 실패 처리하는데(:1089) **로스터에는 흔적이 0** — 운영자는 `준비` 로 보이는 로봇이 왜 일을 안 받는지 알 수 없다. `wire.rs:44` 주석은 *"또는 회로 차단"* 이라 적었고 **코드가 그걸 안 했다** (#150 에서 주석을 코드에 맞게 되돌림). ⚠ **`Offline` 에 접으면 안 된다** — **저자가 다르다**(통신 없음 = 사실 / 연속 실패 제외 = **관제 자신의 판정**). 접으면 *"연락이 안 된다"* 와 *"우리가 뺐다"* 가 한 칸이 되는데 운영자가 할 일은 정반대다. **제자리는 알람 축(B20) 근처** — 「연속 실패로 제외됨」은 **등급 있는 조건**이지 상태 칸이 아니다 | **B20 설계 시** | #150 |
| **B54** | **VDA5050 connection(LWT) 소비자 0 — 통신 축의 재료가 `reported` 하나뿐이다 (#150 실측)** — `ConnectionState{Online,Offline,ConnectionBroken}` + `Vda5050Connection` 이 어댑터 `types.rs:245` 에 **타입만 있고 아무도 안 쓴다**(§3-4 「값은 있는데 아무도 안 만든다」의 또 한 건). TASK-166 ③ 이 통신 축을 `RobotSnapshot.reported` 로 이름을 되찾아 줬지만 그 값이 답하는 것은 *"한 번이라도 보고했나"* 뿐이다 — **연결이 끊긴 것**과 **한 번도 안 온 것**을 아직 못 가른다. MQTT LWT 가 정확히 그 사실을 나르므로 실어댑터 배선(B2) 자리에서 함께 본다 | **첫 실어댑터(B2)** | #150 |
| **B55** | **운영현황 카운트 재조회의 응답 순서 보호 부재 (#171 실사)** — [`FleetView.tsx:318~333`](../../client/src/features/fleet/FleetView.tsx#L318-L333) 이 `/timeline/summary` 를 **15초 주기**로 갱신하고 새 알람이 오면 **즉시 한 번 더** 부른다. 두 요청이 겹칠 수 있는데 `opsCountsLoaded` 에 순서 보호가 없어, 늦게 보난 응답이 먼저 돌아오면 **옛 값이 새 값을 덮는다**. 〔부류〕 RSK-011 과 같은 「나중 것이 이겨야 하는데 그 보장이 없다」 — 다만 값이 찢어지는 것이 아니라 **어느 시점의 것인지가 뒤바뀌는** 문제다(JS 는 단일 스레드라 찢어지지 않는다). 〔심각도〕 **낮다** — 다음 주기(최대 15초)에 정정되고, 화면에 나오는 것은 숫자 하나이며 사람의 조작을 되돌리거나 로봇을 움직이는 값이 아니다. 〔고치는 법〕 요청마다 증가하는 번호를 두고 최신 응답만 반영 — 세 줄쓤. 〔왜 기록해 두는가〕 이 화면은 **#168 에서 같은 클래스에 한 번 물렸다**(「숫자≠목록」 → revert). 그때는 카운트와 목록의 **원천**을 하나로 모아 풀었고(TASK-172 S2), 지금 남은 것은 그 원천을 **읽는 순서**다. 다음에 「숫자가 이상하다」로 돌아올 때 진단을 짧게 하려는 메모다. | 지시 시 — 혹은 그 화면을 다시 만질 때 흔수로 | #171 |
| **B57** | **로그인 서버측 스로틀 (#190 Master 질문 「디도스와 연계해 생각해야 하는가?」)** — 없는 사용자명의 실패는 감사에 안 남긴다(판정 4 ✅ · 붙일 계정이 없다). 그 시도를 **막는 자리는 서버**다: IP · 사용자명 단위 실패 빈도 제한(`/auth/login` · 예 5회/분 초과 = 429 + `Retry-After`). 클라이언트에서 「아이디 없음」을 먼저 가르는 것은 **사용자 열거**(존재하는 계정을 알려 준다)라 하지 않는다 — 존재 여부와 무관하게 같은 응답 · 같은 지연. 현 상태 = 실재 계정만 `failed_login_count` → `locked_until` 잠금 · IP 제한 없음 · 리버스 프록시 없음 | **Master 승인(#190 「제안 승인」)** — 착수 트리거 = 출시 전 보안 경화(HC-2026-08-02-001 과 한 묶음) 또는 인터넷 노출 결정 시 | #190 |
| **B56** | **로봇 초기 위치가 글로벌 개체에 있다 — `robot_instances.seed_pose` 는 배치 성격 (#182 ADR-062 곁가지)** — 설비를 타입·개체·배치로 가르면서 드러났다: 초기 위치는 솔루션마다 다를 수 있는 **배치**인데 글로벌 인스턴스 행이 든다. 후보 = 편집기에서 **배정된 로봇**의 초기 위치를 놓는다(솔루션 오버레이 소유). **로봇 인스턴스의 편집기 신설은 아니다**(ADR-062 결정 7 — 편집기가 로봇에 저작할 것은 초기 위치뿐·생성은 양식·배정 화면 존재). 트리거 = 복수 솔루션이 같은 로봇을 다른 자리에서 시작해야 할 때 · 레이아웃 편집기 개편 특별세션 | #182 |
| **B17** | **2차 뎁스 시안 백로그 트리**(34건·★14) — #117 실사로 C 줄에서 이동: §13 구현 전략(JIT — 신규 패턴만 착수 직전 제작)상 **미리 소진하면 안 되는 목록**이라 청산 대상이 아니다 | 해당 화면 착수 직전(JIT) | #086 → #117 |

**저심각·기록 (지시 시에만)**

| # | 항목 | 출처 |
|---|------|------|
| ~~C1~~ | ~~#105 리뷰 기록 묶음~~ **해소(#117)** — ⓐ governance 테스트 사용자 누적은 **A10(#115)이 이미 해소**(default 스위트 delta 0 판정이 governance 포함, 토큰 헬퍼도 `common::role_token` 네임스페이스 경유 — 확인만 하고 종결) ⓑ determinism in-process 한계는 `determinism.rs` 독 코멘트에 기록(프로세스 전역 상태 클래스는 in-process N-run 이 못 잡는다 — **CI/타 머신 전용 diff 는 flake 가 아니라 이 게이트의 블라인드스팟으로 읽을 것**) ⓒ VDA5050 instant action 고정 `action_id`(`IA-pause` 등)는 **실재 확인 후 발행마다 유일화**(+유일성 테스트; order 경로 `ACT-*` 는 "오더 갱신 시 동일 액션 = ID 유지" 규칙이라 불변) ⓓ 삭제 다이얼로그 닫힘 잔상 = `ConfirmDeleteDialog` 가 마지막 이름을 유지(단일 관통점이라 호출부 전체 일괄 해소) ⓔ RBAC E2E = **Operator·Manager 파라미터화 + 캔버스 Modify 프로브**(DEV 전용 훅 `__probeLayoutTest` 로 월드→화면 좌표 변환·기하 비교, **쓰기 모드 양성 대조 테스트 동반** — 프로브가 빗나가도 통과하는 공허를 막는다) | #105 → #117 |
| ~~C2~~ | ~~장기 이월 묶음~~ **해소(#117) + 큰 작업 2건 트리거 이동(Master 승인)** — ⓐ TASK-049 리뷰 노트 3건: **트립 로봇 in-flight 태스크 스윕**(begin_tick, 에너지 경로의 트립 포기와 패리티 — task_robot 핀·미션이 영구 정체하지 않는다, 단위 테스트 동반) · interrupt `send().await` → **`send_timeout` 1s**(포화 Actor 가 호출 루프를 물고 늘어지지 않는다) · 고배율 rate 1ms hot-loop → **틱 배치**(슬립 바닥 10ms, 가속은 "덜 자기"가 아니라 **한 번 깨서 여러 틱**) ⓑ fleet e2e 헬퍼 추출(`scripted_robot`·`PortHandles::{started,completed,first_dispatched,pause_count}`·`sim_cfg`/`register_sim` — determinism.rs 는 #115 의 의도적 독립 유지) ⓒ TASK-130 struct de-sim: **`SimAdapter`→`StubAdapter` · `SimRobot`→`StubRobot`** 전소비처 10파일(당시 기록 보존), 거취 재결정만 TASK-052+ 트리거 잔존. **TASK-134 고급 traffic → B15 · TASK-104 실드라이버 후속 → B2 병합** | my_state → #117 |
| ~~C3~~ | ~~#097 리뷰 백로그 잔존~~ **해소(#117) + 2건 트리거 이동** — 실사부터 다시 했다(#097 이후 2단 개편·공통화로 지형이 변해 있었다): ⓐ MasterFormDialog 래퍼는 **9/11 이미 흡수돼 있었고** 잔여 `SolutionsView` 1건 교체로 완결 ⓑ CrudTable **제네릭화**(`rows: readonly T[]` — 이중캐스트 **12곳 → 0**, 캐스트는 컴포넌트 내부 1곳으로) ⓒ EditStep 동명 인터페이스 분리(`SkeletonStep` ↔ `InstructionEditStep`) ⓓ chip 공용화(`components/chips.ts` 신설 — `normalizeChips` 이주 + `booleanStateChip`; i18n 키·`isJsonObjectString` 중복은 이미 해소돼 있었음) ⓔ 경로 타입 **부분 조치**: `CrudResource` 유니온(12 세그먼트) — #097 A1(오타 경로가 런타임 404 로만 드러남) 재발 클래스를 `useCrudResource` 에서 컴파일 차단. **임시 경로 20여 곳의 전면 paths 코드젠 전환은 미착수로 기록** ⓕ **서버 CRUD 스캐폴드 = no-action 종결**: 공용 기계(페이지네이션·ETag·TOCTOU 술어)는 이미 `page.rs`, 잔여 반복은 엔티티 고유 SQL·타입 선언뿐이고 순수 CRUD 형태는 ~4개(나머지는 가드·논리삭제·검증으로 분화) — 매크로화는 가치보다 비용(디버깅·opt-out 드리프트)이 크다 ⓖ **DTO 접미사(D2) → B16 이동**(서버 utoipa 스키마 개명 + 재코드젠 동반이라 클라 단독 불가) ⓗ 2차 시안 트리는 **소진 대상이 아니었다**(§13 JIT 원칙 — 착수 직전에만 제작) **→ B17 이동** | #097 → #117 |

---

**〔완료 블록 이관〕** #127~#130 완료 서사 → [state_archive.md](state_archive.md)
`#134 마무리 하베스트 이관분` (R1). #136 원문 → 같은 파일 `#139 마무리 하베스트 이관분`.

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **세션 #146 (2026-08-09, ADR-030 Amendment 1 + 슬라이스 1 + 시안 왕복 4회)**: 상세는
  §다음 시작점 + session_2026-08-09_001.md. **핵심 교훈**: ① **한 문장이 두 축을 겹쳐
  들면 그 위에 선 결정이 통째로 틀린다** — #145 의 *"조직이 셋 섞이고(솔루션=A공장 ·
  로봇 개체=각 제조사)"* 에서 왼쪽은 소유, 오른쪽은 제조사였다. **섞인 것은 제조사 축**
  이었고 소유로만 읽으면 안 섞인다. ADR-030 자체가 §Context(자유 라벨)와 §축 3(소유)로
  **두 읽기를 들고 있었다** — #141 교훈 ①과 같은 부류. ② **조용한 결함은 검증 명령이
  안 보는 자리에 산다** — `apply_frame` 이 0031 이후 죽어 있었고(raw SQL 이라 컴파일 통과 +
  실패는 로그 한 줄), `npx tsc --noEmit` 은 **파일을 하나도 안 봐서**(빌드는 `tsc -b`)
  기존 오류 2건이 숨었고, **CI 에 DB 가 없어 통합 102건 중 78건이 스킵인데 초록**이다
  (스킵이 `passed` 로 세어진다 → B48). ③ **현장 지식이 설계를 두 번 바꿨다** — *"설비는
  인터페이스 표준화가 어렵다"* → **모델 층 폐기**(domain_model 불변식) · *"SSD 카피로
  제조한다"* → **F-1 철회**(이름 프리필) + **TASK-167**(`agent_id` 도 복제된다 · `merge()`
  가 50대를 한 줄로 접는다). ④ **완벽한 식별자는 없다** — 파일·machine-id·하드웨어·서버발급
  전부 어딘가에서 깨진다. 그래서 답은 「완벽한 id」가 아니라 **「어긋났을 때 사람이 이을
  수 있게」**(재바인딩). 세 이월(B44·B51·재바인딩)이 **한 문제의 세 조각**이었다.
  ⑤ **`*` 는 「곧 온다」는 뜻이다** — 안 올 칸에 붙이면 화면이 없는 약속을 한다(한글 이름).
  ⑥ **예외를 상시 안내에 넣지 마라**(Master 2회 지적) — 그 예외가 기본처럼 읽힌다.
  ⑦ **시안은 시안이다**(Master) — 구현이 서면 안 쓰이므로 **모델이 틀린 것만** 고치고
  문구는 구현 때 로케일에서 정한다. ⑧ **내 도구 사고 3건** — perl `s|…|…|` 가 마크다운 표를
  고치다 **문서 1행을 덮은 채 커밋·푸시**됐다(두 커밋 뒤 발견). 여러 줄 치환은 Edit 이 기본.
  **다음(#147) = 시안 확인 완료 → 슬라이스 2(화면 3탭).**

- **세션 #145 (2026-08-08~09, TASK-160 슬라이스 0 + 시안 왕복)**: 상세는 §다음 시작점 +
  session_2026-08-08_004.md. **핵심 교훈**: ① **사본만 읽고 계획을 세웠다** — 리포의
  `design-context.md` 가 #141 판이라 캔버스에서 난 결정 넷(OS 축 포함)을 못 봤고,
  브리핑에서 *"시안을 요청할까요"* 라고 **이미 있는 것을** 물었다. 정본이 딴 데 있으면
  **읽기 전에 당겨온다.** ② **내 발견 셋 중 둘이 내 것이었다** — 「조직 상속·자물쇠」는
  시안이 틀린 것을 내가 *"서버를 고쳐야 한다"* 로 보고했고, 「배포 대상 집합화」는
  **없는 관문을 지키려고 모델을 늘린 것**이었다(실측하니 그 값을 판정에 쓰는 곳은 옛 OTA
  한 곳이고 그것도 자기신고 대조였다). **칸을 늘리기 전에 그 칸이 무슨 일을 하는지 센다**
  — 메모리 `master-data-and-capability-are-the-machine` 에 같은 부류가 이미 있는데 또 걸렸다.
  ③ **집계 함수의 반환형도 계약이다** — `SUM(bigint)` 은 numeric 이라, 캐스트를 빼자
  **뷰는 멀쩡히 서고 목록 조회만 디코딩에서 죽었다.** ④ **backfill 은 데이터가 없으면
  한 번도 안 돈다** — 테스트 DB 가 0행이라 그린이었고, 옛 모양 4행을 심어 태워 보고서야
  계열 2·릴리즈 3·빌드 3 으로 갈리는 것을 봤다(검증 후 삭제, 원장 delta 0).
  ⑤ **기능 하나를 열면 그 옆이 조용히 깨진다** — 승인이 이름을 고칠 수 있게 하자
  `already_registered` 가 이름으로 대조하고 있어 **같은 기계를 두 번 승인시킬 뻔했다.**
  열쇠를 `agent_id` 로 옮겼고, 이름 기능이 없었어도 그게 옳았다. ⑥ **현장 제약이 설계를
  바꾼다** — *"winget·apt 로 깔리는 백그라운드 서비스에 입력 창은 못 띄운다"* 한 줄이
  결속의 입력 자리를 설치에서 **승인**으로 옮겼다. ⑦ **규칙을 늘리지 말라는 교정**
  (Master) — 시안 개입 방식 보정 제안 3건 중 3건 기각. *"너무 완벽하게 Accepted 한 걸
  폭포수처럼 뒤로 못 가는 건 아니니까."* **다음(#146) = 시안 반영 확인 → 슬라이스 1.**

- **세션 #141 (2026-08-06, 거버넌스 개정 + ADR-046·047 + TASK-159·161 + 시안 프롬프트)**:
  상세는 §다음 시작점 + session_2026-08-06_001.md. **핵심 교훈**: ① **한 문장을 두 가지로
  읽을 수 있을 때 둘 다 결정으로 적으면 하나는 근거 없는 결정이 된다** — *"인스턴스 설치 =
  사람"* 을 ⓐ+ⓑ 로 적고 각주에 *"ⓑ 가 아니면 고친다"* 는 안전판을 뒀는데, **본문에는 이미
  확정으로 쓰여 있었고** 읽는 쪽은 본문을 읽는다. **애매하면 본문에서 열어 둔다.**
  ② **Master 반복 지적 — 「선언 ≠ 실물」을 결함 프레임으로 묶지 마라**(*"일부러 선언해 둘
  때도 있다니까?"*). 성격이 셋으로 갈린다: **드리프트**(고칠 것) / **회귀**(내가 낸 것) /
  **의도된 선언**(손대면 안 되는 것). 트리거 대기는 미완이 아니라 **「지금은 아니다」라는
  결정**이고, YAGNI 로 자르면 **나중에 못 만들거나 잊는다** — 메모리
  `intentional-declarations-are-not-drift`. ③ **그 사고를 내가 냈다** — `0663d97`(#139 마감)
  R1 하베스트가 완료 서사를 걷다가 **이월 백로그 표를 통째로 가져갔고** 두 세션이 그걸 몰랐다.
  첫 진단(*"B40·B41 이 어느 원장에도 없다"*)도 **틀렸다** — 항목은 처음부터 표에 있었다.
  깃 이력에서 전문 복원 + R1 에 보호 문구. ④ **집계 규칙이 실물과 어긋날 때 규칙대로 다시
  세면 두 번째 오류가 된다** — 「해소」 문자열 13행 중 **7행이 부분 해소**라, 순진한 재집계는
  **대기 7건을 조용히 지웠을 것**이다. #136 의 「6 해소」가 맞았고 어긋난 건 문장이었다.
  ⑤ **구조 그림이 대화에만 있으면 사라진다**(Master 지적) — 흐름은 워크스루, 결정은 ADR,
  구현 스키마는 `data_model.md` 로 자리를 갈랐다. ⑥ **내가 만든 낱말이 기존 어휘와 겹쳤다** —
  「1층 승격」의 「승격」은 이미 셋(솔루션·KB·이월→TASK)이라 **「계열 실체화」**로 바꿨다
  (#140 의 `SwPack`↔「팩」 충돌과 같은 부류). ⑦ **게이트가 네 번 제 일을 했다** —
  마이그레이션 수 · `openapi.json` · **`crud.rs` 의 스레딩 계약**(주석이 예고한 실패 모드를
  실제로 잡았다) · **포트 크레이트 자체 테스트**(기본값 없는 trait 메서드가 컴파일을 막았다).
  ⑧ **authz 스윕이 인가가 아니라 역직렬화를 재고 있었다** — 프로브 본문이 `{}` 라 `Json`
  추출기가 **게이트 앞에서** 422 를 냈다. **다음(#142) = TASK-064**(재개점은 §다음 시작점).

- **세션 #138 (2026-08-05, 아이콘 단일화 + ADR-045 + CI 정책 + 디자인 채널)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#146 마무리 하베스트 이관분`.
- **세션 #133 (2026-08-04, 5건 처리 + CI 정산)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #130 (2026-08-02, TLS 관통 검증 + B31 ⓐ)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #129 (2026-08-02, B29 슬라이스 1+2)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #128 (2026-08-02, B12 robots scope)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #127 (2026-08-02, ADR-039 + F1·F2)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#145 마무리 하베스트 이관분`.
- **세션 #114 (2026-07-26, A6·A11·A4-a 해소)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #113 (2026-07-26, A3·A8·A4-b 해소 + ADR-031)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #112-B / #112-A (2026-07-26, A7 조직 라벨 + A2 WS 인증)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #111 (2026-07-26, A1 종결 — 기준정보 9/9 2단)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#127 마무리 하베스트 이관분`.
- **세션 #110 (2026-07-26, A1 시안↔실화면 동기화 착수)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#113 이관분`.
- **세션 #109 (2026-07-25, TASK-060 관제 상세 tracer + 공통 빈 상태)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#112 이관분`.
- **세션 #108 (2026-07-25, 갭 청산 + 프레임워크 v1.3.0 + 스트림 B 심화 D1~D4)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#111 이관분`.
- **세션 #107 (2026-07-25, TASK-059B 스트림 B 배경 파이프라인 tracer + ADR-028)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#110 이관분`.
- **세션 #106 (2026-07-23, 이월 백로그 A1~A4 청산 + 프레임 정합 ADR)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#109 이관분`.
- **세션 #105 (2026-07-21, 소규모 이월 2건 + 4앵글 리뷰)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#108 이관분`.
- **세션 #104 (2026-07-21, 지속 이월 일괄 청산 스위프)** — 핸드오프 원문 = [state_archive.md](state_archive.md) `#107 이관분`.
- **그 이전(#099, #098, #097, #033~#068) 핸드오프·재개지점 상세는 [state_archive.md](state_archive.md) (`#106 이관분`·`#105 이관분`·`#104 이관분` 포함).**

---

## Human 확인 필요 사항
> 열린 항목만 유지하고, 해결된 이력은 세션 로그나 관련 기준 문서에 남긴다.

| ID | 항목 | 우선순위 | 관련 문서 | 상태 |
|----|------|---------|----------|------|
| **HC-2026-08-02-001** | **제품 보안 신고 연락처 지정** — #129 에서 승인받은 창구(GitHub 비공개 신고)가 **비공개 저장소에는 없는 기능**이었다(API 404 · 토큰 admin 보유이므로 권한 문제 아님). 지금 `SECURITY.md` 는 *비공개 리포 `[SECURITY]` 이슈*를 창구로 적고, 출시 시 비공개 신고 + 연락처로 바뀐다고 명시해 두었다. **정할 것 = 제품 보안 연락처를 어디로 둘 것인가**(개인 / 별도 보안 메일 / 리포 공개 전환 시 GitHub 창구) — 개인 사전 보유 IP 와 소속의 경계가 걸리는 판단이라 AI 가 정하지 않는다. CRA·PSTI·62443-4-1 이 공통으로 *접근 가능한 창구*를 요구하므로 **출시 전에는 반드시 실물이 있어야 한다**. **Master 결정(#130) = 지금은 기록만, 실물 출시 시 재논의** — *"우리 소프트웨어는 아직 개발중인 것으로 실물이 나오기까지 기록만 해두고 실물 나오면 그때 다시 논의"*. 현재 창구(비공개 리포 `[SECURITY]` 이슈)는 개발 단계에서 성립하고, **되살아나는 트리거는 출시**다(그때 이 항목이 Open 으로 돌아온다) | High | `SECURITY.md` · `04_implementation/vulnerability_management.md` · 세션 로그 #129 · #130 | **Deferred (2026-08-02 #130, Master) — 트리거 = 실물 출시** |
| HC-2026-04-24-001 | **SafetyZonePort 리네임 논의** — `ProtectiveStopPort` 로 확정 (2026-04-25 #054). IEC 61800-5-2 SS1/SS2 + ISO 13849 Protective Stop 매핑. ADR-012 Amendment 2026-04-25 + 12 파일 doc/doc-comment 치환 완료 | Medium | ADR-012 Amendment 2026-04-25, 세션 로그 #054 | **Resolved (2026-04-25 #054)** |

- `우선순위`: `High` / `Medium` / `Low`
- `상태`: `Open` / `Resolved` / `Deferred`

---

## 주요 리스크 / 주의사항
> 현재 영향이 있는 리스크 위주로 유지하고, 닫힌 리스크의 상세 이력은 별도 기준 문서에 남긴다.
> ⚠ **#181 정정** — 이 표에 **닫힌 5건만** 남고 실제로 열려 있는 **RSK-013·RSK-015 가 빠져 있었다**(원장 [risk_register.md](../02_project_definition/risk_register.md) 에는 처음부터 있었다). 열린 것을 위에, 닫힌 것을 아래에 둔다. 상시 배경 리스크 RSK-001~008 은 원장에서 관리한다.

| ID | 내용 | 대응 상태 | 비고 |
|----|------|-----------|------|
| **RSK-013** | **per-hop traffic 게이팅의 head-on 데드락** — 같은 코리도를 역방향으로 통과하는 두 로봇이 서로의 점유 zone 진입을 요청하면 `BasicTrafficManager`(1존 1로봇 · 우선순위·예약 없음)가 양쪽 모두 Wait 로 두어 영구 정지한다. dispatch 시점 1회 plan 이라 차단되어도 재계획이 없다 | **Open (Medium)** | 저밀도 MVP(분리 목적지·동방향 큐잉)에서는 발현하지 않는다. 해소 경로 = **TASK-134**(priority + 예약 lookahead + head-on yield/retreat) + **TASK-135**(이동 중 재계획). 데드락 해소 메커니즘(retreat vs passing-place)은 ADR 후보 |
| **RSK-015** | **conduit MQTT 브로커에 토픽 레벨 ACL 부재** — 내장 rumqttd 0.20 은 접속 인증만 제공하고 SUBSCRIBE/PUBLISH 를 토픽으로 검사하지 않으며 mTLS 인증서 CN 을 auth 훅에 넘기지 않는다(#174 실사) | **Open (수용, Low)** | **결정된 보류** — 관제 간은 브로커 인스턴스 경계로 이미 격리(ADR-053, 관제별 1브로커). 잔여는 한 관제 안 로봇 대 로봇뿐이고 이들은 단일 신뢰 그룹이라 폐쇄망 전제로 수용. 필요해지면 경로 = **ADR-058 로봇별 신원 + 내장 rumqttd 인가 훅** |
| ~~RSK-010~~ | ~~충전 세션 중 contactor Closed → 항상 Emergency alarm 표면화~~ | **Closed (2026-06-30 #071, TASK-104 Part B)** | `is_expected_charging_interlock` presentation contract — UI 소비는 MS-007 |
| ~~RSK-011~~ | ~~Fleet-facing 로봇 health snapshot 의 multi-mutex race 가능성~~ | **Closed (2026-08-23 #171)** | 세 값을 `RuntimeHealthSnapshot` 한 벌로 묶어 `SharedHealth`(arc-swap)가 통째 교체 — 혼합이 구조적으로 불가능. 은퇴된 3셀 모양은 200만 읽기 중 101만 혼합 실측. `risk_register.md` / TASK-103 RV-103-05 동반 해소 |
| ~~RSK-012~~ | ~~`MotionEnvelope` 회생 제동 CCL 제약 미표현~~ | **Closed (2026-06-30 #071, TASK-104 Part C, ADR-005 Amendment #4)** | `max_regen_accel` 분리 필드 + CCL 결선 |
| ~~RSK-014~~ | ~~**Depth-first 진행 순서 리스크 (트리거 3종)**~~ — ① 해소(#098, ADR-023 맵 엔진) · ② 해소(#104, determinism.rs CI 게이트 + ADR-026 sans-IO) · **③ 해소(#171, TASK-140 clippy unwrap/expect 게이트)** | **Closed (3/3, 2026-08-23 #171)** | 프로덕션 93건 → 25건 전환 + 68건 `#[expect(reason)]` 30블록. 정책 = `coding_convention.md` §C.5b / `risk_register.md` / TASK-140 |
| ~~RSK-009~~ | ~~Thermal safety grade 가 BMS flag 에만 의존~~ | **Closed (2026-04-23 #048)** | ADR-005 Amendment #3 + TASK-125 Done |

- `대응 상태`: `Open` / `Mitigating` / `Closed`

---

## 최근 승인된 결정

**#189 (2026-09-06)**: **ADR-067** 월드팩 = 승격 산출물 — 솔루션 생성은 배경 + 배경 버전만, 승격이 핀된 버전 + 오버레이에서 월드팩을 자동 생성해 해시 기록 · 게이트 (a) = IR 조립 dry-run · 생성/재핀 계약과 시안에서 「월드팩」 칸 제거(Master 「동의」 · 0045 예고 후속 · #187 검수 「월드팩 셀렉트 잔류」 종결 · 구현 = TASK-178 S0). **역할 부여 규칙**(ADR 아님 · 정책): 자기 등급 이하만 부여 · 개발자는 개발자만 · 자기보다 높은 계정 편집 불가 — 서버 `require_role_within_reach` + 클라 잠금(#189 구현 ✅).

**#188 (2026-09-05)**: **ADR-065** 버전 있는 기준정보(배경 · 규약 · 작업지시서 · 작업양식) = 한 버전 모델(머리 + 스냅샷 + 핀 · 핀 있으면 저장 = 새 버전 · 롤백 = 복원 발행 · 작업지시서 승인 워크플로 폐지) · **ADR-066** 셀 배열 하나가 로봇 적재 자리와 설비 타입 포트 배열을 선언(배치 시 포트 자동 생성). 둘 다 Master 「이견없음」으로 Accepted. 함께 확정된 권고 = 설비 타입 전원 · 인터페이스 규격 칸 제거 · 연동 참조표 내보내기 = 라이브 솔루션 상세 · 상세 편집 = 읽기 전용 → 「편집」 토글 · 배치 = 선택 후 맵 클릭 + 잠금 기본 ON · 배경 추가 = 임포트 흡수(파일 | 빈 배경).

> ADR 전체 목록·상태·번복(hard-reset/supersede) 이력은 **[adr_registry.md](../03_design_artifacts/adr_registry.md)** 단일 소스에서 관리한다. 현재 등록: **ADR-001~039** (ADR-013 = Superseded by ADR-016). **최신: ADR-039(#127, Amendment 2 = #128 구현) 플릿 정합 — `SyncFleet` 신설, 스냅샷은 소속이지 가용성이 아니다. Amendment 2: 전체 스냅샷에는 **주인**이 붙는다(`fleet_id` 필수 · 주인별 로스터/해시 · 유효 집합은 합집합) · 회수는 **선언 회수**이지 등록 해제가 아니다 · 이번 슬라이스는 robots scope 만(QUIESCE 는 명시 거절, 구현은 `world` 와 함께).** **최근: ADR-031(#113) 측위 프로파일 도메인 — 프레임 정합의 소유 단위를 **로봇 → 측위 구성 집단**으로 이관하며 **ADR-027 §5 저장 키를 정정**(`(robot, frame, map)` → `(측위 프로파일, CAD 배경)`; robot 키는 8점 방문을 로봇 수에 비례시켜 현장 절차를 실행 불가능하게 만든다). 프로파일 = 센서 + 알고리즘 + 버전(센서는 프레임이 아니라 **품질**을 정한다 · 버전은 정체성이 아니라 **staleness 트리거**) · 로봇 **개체**가 참조(모델 아님) · **측위 맵 배포는 우리 책임이고 그것이 곧 재정합 트리거**(배포하면 그 집단 정합 전부 stale — ADR-027 §6 이 처음으로 판정 가능해진다) · 층위(ADR-030 원칙) = 프로파일 카탈로그 / 맵 아티팩트·정합 현장 · 배포는 SW패키지·OTA 축 재사용 검토 · **CAD 맵 ≠ 측위 맵**. 범위 밖: 정합 알고리즘(ADR-027 유지) · 동적 드리프트 · 3D · 자기보고 · 품질 모델.** 직전: **ADR-030(#112) 조직 도메인 확정 — 순수 라벨(격리·권한·과금 경계 아님, 어떤 쿼리도 조직으로 행을 숨기지 않음) · 스레딩 8종(현장·고객)/제외 3종(벤더 카탈로그, 로봇·페이로드는 개체에만) · 전부 nullable + RESTRICT · 사용자만 폼 필수 · 상태 Active/Inactive(새 참조 거부, 기존 유지) · 삭제는 사전 참조 검사 후 사유+대안 · 참조 수는 상세 전용 · 계층은 후속. 범위 밖: 인가·멀티테넌시.** 직전: **ADR-029(#112) Fleet `/ws` 인증 — 서브프로토콜 Bearer(쿼리스트링·단명 티켓 기각) · 공유 HS256 검증(Fleet 은 발급자가 아님, 비대칭 전환은 별도 신뢰 도메인 배포 시) · `token_type=access` 만 통과 · 실패는 종류 불문 업그레이드 전 401 · `JWT_SECRET` 없으면 기동 거부 · `exp` 도달 시 close 4401 + 클라 단일 비행 재발급 재연결. 범위 밖: 인가(역할별 스코프) · 로그아웃 즉시 폐기.** 직전: **ADR-028(#107) 배경 임포트 파이프라인 — 파싱·타일 렌더·해시 산출 전부 서버(클라 WASM 기각) · `MapVersion` 실체화(발행 후 불변) · 자산 = 파일시스템 + DB 메타 · 타일 = 256px z0~z9 희소 사전 렌더 · CRS 는 배경 버전에 고정, extent 는 산출값. OQ-UI-001 Closed, tech_stack·ui_spec "WASM" 표기 정정. 구현 = TASK-059B 스트림 B.** 직전: **ADR-027(#106) 로봇→CAD 프레임 정적 정합 — N-점 대응 SE(2) 강체변환(스케일 1 고정)·점별 평균·폐형 최소제곱·순수 변환 적용(fusion 전 단계, A1과 직교). 구현=TASK-156(MS-012). 동적 드리프트·3D는 후속.** 직전: **ADR-026(#104) sans-IO 도메인 전이 규율 — 신규 전이 코드=순수 `step(state,input)→(state',events)` 기본값, 소급 없음, TASK-139 게이트가 최후 방어선.** 직전: **ADR-025(#101) Fleet 실시간 채널 utoipa 편입 · ADR-024(#099) 배경/`Map`/레이아웃 3층 명명 — `layouts` 식별자 폐기, #097 백로그 D1 해소, 서버·클라 리네임 동반(별칭 없음).** 직전: **ADR-023(#098) 맵 렌더링 엔진 = OpenLayers 단일(MapLibre 대체) — 개념설계 OL 선정을 ADR 없이 뒤집은 2026-03-31 반전 정정, TASK-138 스파이크 실측 근거, 결정범위=실내 비지리 CAD.** 이 표는 stale 중복이라 제거(#074) — 상세는 registry → `adrs/ADR-*.md`. **최근: ADR-021·ADR-022 + ADR-002 Amendment(#083, 작업 명령 도메인) — ADR-021(Order/Mission/Task 3-tier + L0~L4 + VDA5050 3.0 경계 + StepKind 고정/지시 + 신규 JobTemplate·MissionGroup) · ADR-022(크로스맵 미션, "CAD당 단일 라이브"→"관제 연결" 정정) · ADR-002 Amendment(능력 원천=factsheet + Capacity 정량 층). 캐노니컬 domain_model/ui_spec/ia_map 편입은 TASK-141. 직전 ADR-020(#080) Layout/Solution/Bundle.**

---

## 최근 변경 파일 / 산출물
> 최근 핵심 변경만 짧게 남기고, 장기 이력은 세션 로그에 누적한다.

| 파일 | 변경 요약 | 관련 작업 |
|------|----------|----------|
| — | 최근 변경 파일 / 산출물 상세 이력(TASK-020 ~ TASK-123D)은 세션 로그 및 [state_archive.md](state_archive.md)로 이관 (MS-005/003/010/004 누적) | 이관됨(#074) |

---

## 활성 산출물
> Intent/Milestone 의 전체 목록·상태·비고는 registry 단일 소스에서 관리한다. 이 섹션은 중복 표를 두지 않고 현재 스냅샷 + 포인터만 유지한다(#075, 상태 drift 표면 제거).

- **Intent:** INT-001~008 전부 **Approved**. 목록/상세 = [intent_registry.md](../02_project_definition/intent_registry.md) → `intents/INT-*.md`.
- **Milestone:** 전체 목록·상태·의존·Task 범위 = [milestone_registry.md](../04_implementation/milestone_registry.md) → `milestones/MS-*.md` (SSOT). 현재 스냅샷:
  - **Done:** MS-001, MS-002, MS-003(#068), MS-005(9/9 #073), MS-010(#065)
  - **In Progress:** MS-007 Solution Client(#076 착수 — Slice 0 + Foundation Sprint P1~P4), MS-004 (Phase 6 잔여 — TASK-040/041, TASK-099)
  - **Planned:** MS-006, MS-008, MS-009, MS-011, MS-012, MS-013
- 상태값 범례(`Planned`/`In Progress`/`Review`/`Done` 등)는 각 registry 하단 정의를 따른다.

---

## 컨텍스트 로딩 가이드 (Context Loading Guide)

### 핵심 규칙

- 항상 로드: 이 문서(`project_state.md`), `02_project_definition/deliverable_plan.md`, `members/<이름>/workspace/my_state.md` (1인 프로젝트도 동일 경로), 최신 세션 로그
- 팀 프로젝트에서는 `members/team_board.md`도 함께 로드한다.
- 현재 Phase 관련 목록 문서를 먼저 읽고, 필요한 기준 본문과 상세 문서를 추가한다.
- `templates/`, `imported_context/`, `06_evolution/state_archive.md`, 오래된 세션 로그는 기본적으로 로드하지 않는다.
- **`06_evolution/state_archive.md`** = 과거 세션 서사·이력 아카이브(Log 역할). project_state 의 요약이 포인터로 가리키며, 특정 과거 세션(#0NN) 맥락이 필요할 때만 해당 섹션을 연다. 매 세션 로드 대상 아님.
- `cowork.md`, `session_protocol.md` 등 규칙 문서는 첫 세션 숙지 후 필요할 때만 관련 섹션을 참조한다.
- imported context는 필요한 사실을 추출해 기준 문서에 반영한 뒤 보조 근거로만 활용한다.

### 권장 로딩 순서

1. `project_state.md` -> `deliverable_plan.md`
2. `members/<이름>/workspace/my_state.md` + 최신 세션 로그
3. 현재 Phase 관련 목록 문서 / 기준 본문
4. 필요한 상세 문서 (`INT-*`, `MS-*`, `TASK-*`, `ADR-*`)

### 역방향 인덱스 (필요한 데이터 → 어디를 보나)

> project_state 는 "현재 + 포인터"만 유지한다. 상세가 필요하면 아래 표대로 한 단계씩 따라간다.

| 필요한 것 | 먼저 | 상세 |
|-----------|------|------|
| 과거 세션 맥락 / 완료 서사 | `06_evolution/state_archive.md` | 해당 `members/*/workspace/session_logs/session_*.md` |
| ADR 결정·상태·번복 이력 | `03_design_artifacts/adr_registry.md` | `adrs/ADR-*.md` (본문 = 현 결정만, Rule 1; 이력은 registry 비고 + commit + 세션 로그) |
| Task 상세·수락기준 | `04_implementation/task_registry.md` | `tasks/TASK-*.md` (있으면) — 없으면 registry 비고 + 세션 로그 |
| Milestone 범위·진척 | `04_implementation/milestone_registry.md` | `milestones/MS-*.md` |
| 리스크 상세 | project_state `주요 리스크` | `02_project_definition/risk_register.md` |
| 재사용 인사이트/패턴 | `06_evolution/knowledge_base.md` | 관련 세션 로그 |

- 개별 `tasks/TASK-*.md` 는 전 Task 에 존재하지 않는다(예: TASK-051/104 없음). 없으면 `task_registry.md` 비고 + 세션 로그가 SSOT.

### 단계별 로딩 맵 (Phase Map)

| Phase | 즉시 로드 | 필요 시 참조 |
|-------|----------|-------------|
| **Define** | `02_project_definition/intent_registry.md`, `02_project_definition/user_story_registry.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `02_project_definition/risk_register.md`, `02_project_definition/deliverable_plan.md` | `02_project_definition/intents/INT-*.md`, `02_project_definition/user_stories/US-*.md`, `02_project_definition/domain_glossary.md` |
| **Design** | `03_design_artifacts/adr_registry.md`, `03_design_artifacts/domain_model.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md`, `03_design_artifacts/tech_stack.md` | `03_design_artifacts/adrs/ADR-*.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `03_design_artifacts/ui_spec.md` |
| **Build** | `04_implementation/milestone_registry.md`, `04_implementation/task_registry.md`, `04_implementation/coding_convention.md`, `04_implementation/review_checklist.md` | `04_implementation/milestones/MS-*.md`, `04_implementation/tasks/TASK-*.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md` |
| **Verify** | `05_verification/test_strategy.md`, `05_verification/test_case.md`, `05_verification/verification_evidence.md`, `04_implementation/task_registry.md`, `05_verification/quality_gate.md` | `04_implementation/tasks/TASK-*.md`, `02_project_definition/requirement_spec.md`, `03_design_artifacts/*` |
| **Evolve** | `06_evolution/*` | 필요에 따라 전체 프로젝트 문서 |
| **Deliver** | `07_delivery/*`, `05_verification/quality_gate.md`, `05_verification/verification_evidence.md` | `02_project_definition/deliverable_plan.md`, 전체 프로젝트 문서 |

---

## 작성 / 유지 규칙

- 이 문서는 세션 로그를 대체하지 않는 공유 재개 인덱스다.
- 표와 요약 섹션에는 현재 실제 값만 적고, 값이 없으면 `없음`으로 적는다.
- `INT-*`, `MS-*`, `TASK-*` 표기는 형식 안내일 뿐이며, 실제 값이 생기면 바로 교체한다.
- **완료 서사 하베스트 규칙 (R1 — #103 신설, 재발방지):** 구 규칙("길어지면 압축")은 트리거가 없어 `다음 시작점`·`AI 핸드오프 메모`가 #073까지 append-only로 쌓였다(#074 다이어트 후 재증식, #103 진단 67 KB). → **`다음 시작점`·`AI 핸드오프 메모`는 최근 3세션만 본문 유지.** `마무리` 선언 시 그보다 오래된 완료 서사(✅완료/핸드오프 블록)는 [state_archive.md](state_archive.md) `이관분` 섹션으로 **원문 이관(append-only)** 하고 본문엔 1줄 포인터만 남긴다.
  - ⚠ **하베스트 대상은 완료 서사뿐이다 — `### 이월 백로그 표`는 하베스트 대상이 아니다 (#141 재발방지).** `0663d97`(#139 마감)이 완료 블록을 걷어 내면서 **이 표를 통째로 가져갔고**, 두 세션 동안 아무도 그 부재를 몰랐다. 이 표는 **길어져도 본문에 남는다** — 트리거를 기다리는 항목은 *미완*이 아니라 **「지금은 아니다」라는 결정**이고, 그것을 기억하는 장치가 이 표뿐이다. 줄이고 싶으면 **해소된 행을 지우는 것이 아니라 해소 표기로 접는다**(현행 `~~취소선~~` 관용구).
- `한 줄 상태`·`현재 작업 스트림`은 3~5줄 이내로 유지한다.
- 같은 사실을 여러 섹션에 반복하지 말고, 요약 1회 + 관련 ID/문서 경로로 연결한다.
- 세션 로그의 raw 메모, 미확정 가설, 1회성 디버깅 흔적은 그대로 복사하지 않는다.
- `최근 변경 파일 / 산출물`, `Human 확인 필요 사항`, `주요 리스크`는 항목이 없더라도 `없음` 상태를 명시한다.
