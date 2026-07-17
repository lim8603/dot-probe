# Design Brief — TASK-137 작업지시서(Work Instruction Pack) JIT 시안 (Claude Design 핸드오프)

> Claude Design(프로젝트 "프로브")이 읽고 시안을 제작하기 위한 작업 계획서. 산출물(`.dc.html`)은 DesignSync `get_file`로 임포트되어 React+MUI로 구현된다.
> **v2 (#094 종반) — W1 재작업 대상.** 시안 리뷰·도메인 논의 결과 **콘텐츠 모델 확정 = 리치 가이드**(design_decisions_task_command §F): 작업지시서 = 로봇이 읽는 **해석형 리치 가이드**, 구조/파라미터는 작업양식(JobTemplate) 책임. 따라서 **W1을 구조화 파라미터 폼 → 리치 텍스트 본문 에디터로 재작업**한다(§3 v2). **W2 `ApprovalWorkflowHeader` · `WorkInstructionMasterDetail`(리치 스텝 읽기뷰) 은 제작 완료·유효 — 재작업 대상 아님.** 첨부(사진/도면)는 스코프 A(블롭) 이월. required_capabilities·활용 조건은 관제(MS-006) 이월.
>
> ~~v1 (#094)~~ — W1을 구조화 스텝 편집기(step_type+params)로 설계했으나, 그 구조는 작업양식 책임과 중복이라 기각(§F Opt 2 기각).

---

## 0. 제품 컨텍스트

**Probe** — AMR 관제/로봇 제어 시스템의 웹 클라이언트. 산업용 관제 도구로, 신뢰감 있고 정보 밀도 높은 전문가용 UI. 작업지시서 = **AGI 휴머노이드가 읽고 해석해 수행하는 상세 가이드**(로봇 내부 해석 층 — Fleet Task와 분리). 이번 2장은 **컴포넌트 단위 프레임**(CrudFormFrame·GatePanel 선례와 동일)으로 단독 제작한다.

- 디자인 시스템 = **Probe Design System**(앱 등록됨). Light + Dark 둘 다.
- 상태 변형은 컴포넌트 `$preview` props 토글로 표현(#086 원칙: 컴포넌트 파일이 SSOT).
- 데모 데이터는 한국어, 도메인 값 사용.

## 1. 도메인 규칙 (관통)

- 작업지시서 = **기준정보**("무엇이 존재하는가 — 정의+승인"). 실행(Task/Mission)은 운영(관제) 소속 — 실행 상태·진척은 이 화면에 인라인 금지(§11).
- **안전 불변식(핵심)**: ① **Approved 팩만 솔루션에서 사용 가능**(BR-SOL-08) ② **해시 불일치 시 절대 실행 안 함**(BR-ROB-06) ③ **승인 시 같은 계보(family)의 이전 Approved 버전 자동 비활성**(BR-SOL-08).
- **승인 상태머신**: `Draft → Review → Approved`(+ 승인으로 밀려난 이전 버전 = `Superseded`). 편집은 **Draft 에서만**. 승인은 서버가 평가하며 `approved_by`(사용자)·`approved_at` 기록.
- 해시(SHA-256)는 **서버가 콘텐츠에서 계산**한다 — 클라는 표시만(위조 불가). 콘텐츠(스텝) 변경 시 해시가 바뀐다는 것이 읽혀야 함.
- 쓰기 = 기준정보 공통(RBAC: `solution:write` = Dev/Admin). 성공/에러 Snackbar 는 구현 몫 — 시안엔 인라인 상태만.

## 2. 데이터 형태

**Pack:** name(명칭) · family_id(계보, 숨김) · pack_hash(SHA-256, 표시 전용) · approval_state · approved_by/at · zone_binding(**이번 범위 밖 — 시안 제외**).
**Step(순차, 리치):** sequence(순서) · **body(자연어 지시문 — 스텝의 본체)** · step_type(**선택적 서술 카테고리** — 강제 enum 아님). parameters=JSON 은 `{ body }` 컨벤션으로 본문을 담는다(서버 스키마 유효).

- **body 예시**(AGI가 읽고 해석): "지정된 랙 앞에 정차하고 QR 코드를 스캔하여 위치를 확인한다.", "적재함을 개방하고 대상 품목을 픽업한다. 파손 위험 품목은 저속 모드로 전환한다."
- **step_type 선택 태그 어휘**(있으면 분류/색): 이동(Move) · 인식(Perceive) · 조작(Manipulate) · 확인(Verify). **없어도 됨** — 구조가 아니라 서술.
- **첨부(사진/도면/체크리스트) = 이월**(파일 저장=스코프 A 블롭). 이번 시안엔 placeholder(칩/아이콘)만 표시, 실제 업로드 없음.

---

## 3. 시안 W1 (v2 재작업) — 리치 Step 편집기 (`InstructionStepEditor.dc.html`)

**목적:** 작업지시서 상세의 **리치 스텝 시퀀스 편집** 패턴 확정 — 순서 있는 스텝 목록을 drag-and-drop 재정렬 + **각 스텝의 자연어 지시문(본문) 편집**. (v1의 타입별 정형 파라미터 폼은 폐기 — 구조는 작업양식 책임.)

**구성:**
- 섹션 헤더 "작업 스텝" + "스텝 추가" 버튼. 하단 "총 N 스텝 · 예상 해시 갱신" 캡션.
- **스텝 행(카드형 리스트):** 좌측 **drag 핸들**(⋮⋮) + 순번 배지(1,2,3…) + (선택) step_type 칩(이동/인식/조작/확인 — 있으면 색) + **본문 1~2줄 프리뷰** + 우측 편집/삭제 아이콘. drag 시 순번 재계산이 읽혀야 함(플레이스홀더/그림자).
- **스텝 편집(인라인 확장 또는 우측 패널):** 
  - **본문 = 멀티라인 리치 텍스트 영역**(주 입력 — "무엇을 어떻게 수행하는지 자연어로 기술"). 필수.
  - (선택) **카테고리 셀렉트**(이동/인식/조작/확인 — 분류/색용, 비워도 됨).
  - (선택) **첨부 placeholder**(사진/도면/체크리스트 칩 자리 — 실제 업로드는 스코프 A 이월, 시안엔 "첨부 추가" 비활성 힌트만).
  - 하단 "저장 시 이 스텝의 변경이 pack_hash 재계산에 반영됩니다" 캡션.
- **Draft 전용 편집**: Approved/Review/Superseded 상태에선 편집기 **읽기 전용**(잠금 아이콘 + "승인된 지시서는 편집할 수 없습니다 — 새 버전을 만드세요").

**변경 요지 vs v1**: 타입별 정형 필드(목표지점·속도·그립힘…) **전면 제거** → **자연어 본문 텍스트 영역**이 스텝의 본체. step_type 은 필수 구조 드라이버가 아니라 **선택적 서술 태그**로 강등. `$preview` props(mode/dragState/stepCount)는 v1 유지.

**상태(`$preview` props):**
| prop | 값 | 표현 |
|------|-----|------|
| `mode` | edit / readonly | Draft 편집 가능 / 승인·검토 중 잠금 |
| `dragState` | idle / dragging | 재정렬 드래그 중 플레이스홀더 |
| `stepCount` | populated / empty | 스텝 있음 / 빈 상태("스텝을 추가해 지시서를 구성하세요") |

## 4. 시안 W2 — 승인 워크플로우 헤더 (`ApprovalWorkflowHeader.dc.html`)

**목적:** 작업지시서 상세 상단의 **승인 상태머신 + 해시 + 계보** 헤더 패턴 확정. 솔루션 승격 게이트(J6)와 유사하나 대상이 지시서 버전이다.

**구성:**
- 상단 = 명칭 + **상태 칩**(Draft=중립 / Review=주의 / Approved=성공 / Superseded=흐림). 우측 = 상태별 액션 버튼: Draft→"검토 요청"(Review로) · Review→"승인"(Approved로, Dev/Admin) + "반려"(Draft로) · Approved→"새 버전 만들기"(clone→Draft).
- **해시 표시:** `pack_hash` 축약 8자리(monospace) + 복사 아이콘 + "SHA-256 콘텐츠 해시" 캡션. 콘텐츠 미저장 변경이 있으면 "해시는 저장 시 재계산됩니다" 주의.
- **승인 메타:** Approved 상태면 "홍길동 승인 · 2026-07-17 14:20" 표시.
- **계보 링크:** "이 지시서의 버전 계보 보기" → J2 VersionLineagePanel(배경/SW 변형과 동일 계보 서브컴포넌트, family 기준). Superseded 배지가 계보에서 어느 버전에 밀렸는지.
- **BR-SOL-08 안내:** 승인 확인 다이얼로그에 "이 버전을 승인하면 같은 작업지시서의 이전 Approved 버전이 자동 비활성(Superseded)됩니다" 명시.

**상태(`$preview` prop `state`):**
| state | 표현 |
|-------|------|
| `draft` | Draft 칩 + "검토 요청" 버튼 + 해시 "저장 시 재계산" |
| `review` | Review 칩 + "승인"/"반려" (권한 보유 표시) |
| `approved` | Approved 칩 + 승인 메타 + "새 버전 만들기" |
| `superseded` | Superseded(흐림) 칩 + "이 버전은 최신 승인본으로 대체됨" + 계보 링크 |

---

## 5. 산출물 규격

- 파일 2개: `InstructionStepEditor.dc.html` · `ApprovalWorkflowHeader.dc.html` — 컴포넌트 단독 프레임(AppShell 없음), light/dark.
- 이후 React+MUI 구현이 시안과 시각적으로 일치해야 함. 상태 변형은 `$preview` props로.

## 6. 참조

- [design_brief_058A.md](design_brief_058A.md) J1 CrudFormFrame · J2 VersionLineagePanel(계보 준용) / [design_brief_058E.md](design_brief_058E.md) J6 GatePanel(승인 다이얼로그 준용)
- [design_brief_058C.md](design_brief_058C.md) J3 SchemaFields(스텝 파라미터 동적 폼 준용)
- [ui_spec.md](ui_spec.md) §3.1.1(작업지시서 행 = 패턴 A, Step 편집기, 버전·승인) / [ia_map.md](ia_map.md) §3·§6(`/master/work-instructions`, 패턴 A + 버전/승인)
- domain_model §WorkInstructionPack(Root + PackHash·ApprovalState·ZoneBinding, 불변식 3) · BR-SOL-08 · BR-ROB-06
- [design_decisions_task_command.md](design_decisions_task_command.md)(작업지시서 명명·StepKind) · task_command_domain_model(StepKind Primitive/PackRef)
- 서버 스키마: `servers/solution/migrations/0009_create_work_instruction_packs.sql`·`0010_create_instruction_steps.sql` (구현 = TASK-137, family_id 는 migration 0017 신설)
