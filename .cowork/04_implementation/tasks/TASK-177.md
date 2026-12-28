# TASK-177 — 공통 버전 모델 UX (배경 · 규약 · 작업지시서 · 작업양식, ADR-065)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#193)** — S0 서버 정합(#192 · 0053) · S1 공통 조각(#193) · **S2 넷 화면 정합(#193)** 완주. 시안 괴리(판단 3 + 「편집기 열기」 잠김)는 **일괄 시안 정리 회차**에 모아 다룬다(Master #193) |
| 담당 | Forge + Lux |
| Milestone | MS-007 (Solution Client) |
| Intent | INT-005 |
| 선행 | ADR-065 Accepted(#188) · 시안 = `design/{Map,Protocol,WorkInstruction,JobTemplate}MasterDetail.dc.html`(B 회신 #189) · 배경 복원 발행 = TASK-175 S0 Done |
| 후행 | 디자인 C 회신(솔루션 1페이지의 「핀 올리기」 UX 는 C) |
| 유래 | `design/design-context.md` §🎨 2차 마스터 수정 B + §✅ 시안 반영 (2026-09-06) + §📥 수신 #189 |

---

## 목표

넷(배경 · 규약 · 작업지시서 · 작업양식)이 **같은 버전 UX** 를 갖는다 — 상세 카드는 읽기로 열리고 탭 둘(구성 · 버전) · 「편집」 토글 + 저장 막대(핀 안내 「핀한 솔루션 n → 저장하면 v{n+1}」 · 취소 · 저장) · 「버전」 탭 = 버전 · 발행 시각 · 설명 · 참조 n + 「이 버전으로 되돌리기」(다이얼로그 = 옛 설명 읽기 + 새 설명 필수) · 배경만 「편집」= 「편집기 열기」(같은 꼴).

## 서버 실사 (#189)

| 도메인 | 지금 | 이 TASK 에서 |
|---|---|---|
| 배경 | `map_versions` 불변 · ~~`description`~~ **#191 = `restored_from` · `created_by_name`(0052)** · `POST …/versions/{v}/restore`(**무본문** · 자산 폴더 공유) · 참조 = 솔루션 핀 · **화면 = #191 Done**(버전 · 발행 시각 · 발행자 · 출처 · 참조 n · 현재 칩 · 되돌리기 확인만 — 넷의 레퍼런스) | 버전 표에 **참조 n** 노출(핀 카운트) · 화면 |
| 규약 | 머리 + `protocol_versions` 스냅샷 · 핀 있으면 PUT = 새 버전 · `GET /protocols/{id}/pins` · `referenced_by{live,draft}` | 스냅샷 표에 **설명 · 발행 시각 · 참조 n** · `POST …/versions/{v}/restore` |
| 작업지시서 | `family_id` + `pack_hash` + `approval_state` + submit/approve/reject/clone | **승인 워크플로 철거(ADR-065 ⑦)** → 머리 + 스냅샷 + 핀 규칙 · restore · 참조 n |
| 작업양식 | `version` = If-Match 잠금만 · 스냅샷 없음 | `job_template_versions` 스냅샷 + 솔루션 핀(ADR-065 ⑧) · restore · 참조 n |

## 슬라이스

| # | 내용 | 상태 |
|---|---|---|
| S0 | 서버 계약 정합 — 넷 공통 버전 행 `{version, published_at, published_by, origin, referenced_by}`(**#190 ADR-065 Amendment 1 — 설명 칸 없음 · 출처 = 저장/복원(원본 버전)/임포트**) · restore 3종(본문 없음 · 확인만) · 작업지시서 승인 철거(마이그레이션) · 작업양식 스냅샷 · openapi 재생성 | **Done (#192)** — **0053** = `protocol_versions.created_by/restored_from` + 뷰 `protocol_version_rows` · `work_instruction_versions`(계열 이관: family 마지막 생성 팩 = 머리 · 계열 팩 = v1..vn 스냅샷 · 작업양식 `PackRef` 머리로 치환 · 비머리 삭제) + `work_instruction_packs.version` + `approval_state/approved_by/approved_at/family_id` DROP + 뷰 `work_instruction_rows`(pack_data 제외 · 참조 수) · `work_instruction_version_rows` · `job_template_versions`(현재 머리 백필) + 뷰 둘 · `solutions.work_instruction_pins` · `job_template_pins`(`[]`). 라우트 = 넷 공통 `GET /{domain}/{id}/versions[/{v}]` · `GET /{domain}/{id}/pins` · `POST /{domain}/{id}/versions/{v}/restore`(무본문 · 머리 = 409 · 시스템 규약 = 409). 규칙 = 규약 · 작업지시서 PUT = 핀 없으면 제자리(스냅샷 행 갱신 · created_at = now) / 비초안 핀이면 `+1` · **작업양식 PUT = 항상 `+1`(⑧ 잠금 번호 = 머리 번호)** · 삭제 = 참조 솔루션 있으면 409. `submit/approve/reject/clone` 철거. 테스트 = `tests/versions.rs` 3(작업지시서 핀 → v2 · 복원 제자리/`restored_from` · pins · 삭제 409 / 작업양식 저장마다 버전 · 복원 v3 / 규약 복원 + 발행자 이름) · crud 승인 테스트 → 머리/스냅샷 · governance If-Match · authz 라우트 3 · list_contract · test_support 스탬프 7 · openapi + gen:api. **클라 최소 정합 동승**: 목록 `v{n}` 열 · 상세 머리 = 이름 + `v{n}` + 핀 n 칩(해시 없음) · `ApprovalWorkflowHeader` 삭제 · 작업양식 PackRef = 전 팩 · 로케일 승인 어휘 제거 · 안내 드로어 작업지시서 「승인」 → 「버전」 · e2e work-instructions/job-templates 갱신. **핀 기록자 없음** = 솔루션이 작업지시서 · 작업양식을 참조하는 축이 없어 두 핀 열은 `[]`(계약 조각 `*` · TASK-060 오더 축 / TASK-178) |
| S1 | 화면 공통 조각 — `VersionTab`(표 + 되돌리기 다이얼로그) · `EditToggleBar`(저장 막대 · 핀 안내) · 상세 카드 탭 둘 | **Done (#193)** — 공통 조각 = `components/master/VersionTab.tsx`(표: 버전 · 발행 시각 · 발행자 · 출처 · 참조 n · 「현재」 칩 · 행 버튼 「되돌리기」 + 확인 다이얼로그 — 결과 문구 = 핀 있으면 「v{n+1}」 · 없으면 「v{head} 제자리」) · `EditToggleBar.tsx`(카드 바닥 저장 막대: 핀 안내 3형[제자리 / 핀 n곳 → v{n+1} / 저장하면 v{n+1}] · 취소 · 저장) · `versionRows.ts`(`toVersionRow` · `sortNewestFirst` · `pinNoteFor` · vitest 5) · `features/master/useVersions.ts`(`useVersionList` = `GET /{domain}/{id}/versions` 배열 · 키 전환 렌더 중 폐기) · `MasterDetailShell` +`tabs`(구성 · 버전 n) · `editing`(「편집 중」 칩 · 편집 버튼 숨김) · `footer`. 로케일 = common `detail.compose/editing` · `editBar.*` · `versions.*` ko/en/zh. **첫 소비자 = 규약**(카드 읽기로 열림 → 헤더 「편집」 → 격자 해제 → 저장 막대 → 「버전」 탭 → 되돌리기 · 인라인 Alert 막대 은퇴) · 브라우저 실측 = 라이브 솔루션이 v1 핀 → 「핀한 솔루션 1곳 → 저장하면 v2」 → 저장 v2 → 버전 탭 2행(v1 참조 1) → 되돌리기 「v2 제자리 · 출처 v1 에서 복원」 → 토스트 · 출처 갱신. e2e protocols 재작성(5). **판단 3** = ① 행 버튼 낱말 「되돌리기」(시안 「이 버전으로 되돌리기」는 카드 폭 560 에 안 들어감 · 다이얼로그 제목이 「v{n} 로 되돌리기」) ② 핀 없을 때도 제자리 안내 한 줄(시안은 무표시 — 저장이 무엇이 되는지 늘 말한다) ③ 되돌리기 결과 문구는 서버 규칙 그대로(핀 없으면 제자리 · 시안 「v{n+1}」은 핀 있을 때만) |
| S2 | 넷 화면 정합 — 규약(이름 · 조직 · 매체 · 접점을 카드 안 인라인으로 — 지금은 목록 행 연필 다이얼로그 · 편집 밖 값 한 줄) · 작업지시서(`MasterDetailShell` 로 이관 + 탭 둘 + 편집 토글 · 「편집」 다이얼로그 은퇴 · 승인 어휘 전부 제거) · 작업양식(카드 안 골격 편집 + 편집 토글[저장마다 새 버전 안내] · 버전 탭 · `MissionSkeletonEditor` 다이얼로그 은퇴) · 배경(`BackgroundMapVersions` → `VersionTab` · 「편집기 열기」 · 참조 솔루션 표 = 넷 공통) · 안내 드로어 「아직 없는 것」 절 → 「편집과 버전」 · 「되돌리기」 · v1 꼬리말 · e2e 넷 | **Done (#193)** — 넷 전부 `MasterDetailShell` 카드(탭 둘 · 「편집 중」 칩 · 저장 막대 · `VersionTab` · `ReferenceTable`). **규약** = 이름 · 매체 · 접점 · 조직을 카드 안 인라인(`headerEditor` · 속성 `editor` 슬롯) · 목록 행 연필 제거(다이얼로그 = 생성만) · 참조 = `ReferenceTable`(배치 수 꼬리). **작업지시서** = 패널이 셸을 스스로 세움(명칭 · 조직 · 스텝 편집 · 삭제는 카드 · `useReferenceList` 핀 안내 · restore). **작업양식** = 카드 안 골격 편집(명칭 · 설명 · 조직 · `MissionSkeletonEditor`) · 「편집」 다이얼로그 은퇴 · 저장마다 v{n+1} 안내 · restore 늘 bump. **배경** = `BackgroundMapVersions`/`BackgroundReferencingSolutions` → 공통 조각(출처 `originOf` · 참조 n = 핀 솔루션 목록) · 「편집기 열기」 잠김 + 사유(TASK-175) · 「새 버전 발행」 유지 · 이름/설명 편집은 다이얼로그 그대로. **안내 드로어** = 「아직 없는 것」 → 「편집과 버전」 · 「되돌리기」(규약 · 작업지시서) · 작업양식 s5 신설 · 배경 s6 = 편집기 잠김 설명 · **v1 꼬리말** = 시안 문구. e2e = protocols 5 · work-instructions 5 · job-templates 5(v1 → v3 되돌리기) · backgrounds 6 · 전체 스위트 91 통과 · 1 skip · 실패 2 = sw-packages(로컬 전제 미충족 · 기존). 커밋 4(규약 · 작업지시서+작업양식 · 배경+드로어 · 전부 `[skip ci]`) |

## 디자인 B 회신 (#189 반입)

- 답 A = 되돌리기 다이얼로그 설명 두 줄(diff 없음) · B = 핀 안내는 저장 막대 · C = 배경 「편집기 열기」 같은 꼴.
- 지키지 않은 것(수용) = 저장 막대 「취소 / 저장」(「되돌리기」 낱말은 버전 복원 전용) · 저장 막대는 버전을 가진 넷에만 · 작업양식 구조 편집(노드 추가 · 연결)은 밖.
- 🗑 `ApprovalWorkflowHeader` · `VersionLineagePanel` 은퇴(삭제 · `design_briefs_retired.md`).
- 구현 답 = ~~복원 설명은 사람 한 줄만(서버 꼬리 · 출처 필드 없음)~~ **#190 무효 — 버전 설명 폐지 · 출처는 구조 필드** · 역할 상한 = 보는 사람 등급(TASK-176 사용자) · 셀 별칭 칸은 다음 판. **#191 시안 수신(④)** — 버전 탭 넷(`Protocol` · `WorkInstruction` · `JobTemplate` · `Map`) 열 = 버전 · 발행 시각 · 발행자 · 출처(임포트 · 편집기 · 저장 · 「v{n} 에서 복원」) · 참조 n · 되돌리기 = 확인만(「되돌리면 v{n+1} 이 됩니다 — 출처에 v{n} 이 적힙니다」) · `Map` 발행 = 변경 목록 + 타일 안내.

## 메모

- ui_spec §상세 카드 「예외 1건」(작업지시서가 `ApprovalWorkflowHeader` 를 갖고 `MasterDetailShell` 로 감싸지 않음)은 S2 에서 예외 해소 — 넷 다 `MasterDetailShell`.
- 로케일: 저장 막대 「취소 / 저장」 vs 버전 탭 「이 버전으로 되돌리기」 — 두 뜻은 갈려야 한다(디자인).

## TASK-176 에서 넘어온 것 (#192)

- 작업지시서 · 작업양식 추가 다이얼로그(#192)의 **꼬리말이 버전 어휘를 쓰지 않는다** — 「임포트한 스텝으로 초안이 만들어집니다 / 스텝 없는 초안이 만들어집니다」(작업양식 = 「…양식이 만들어집니다」). S2 에서 시안 문구 「임포트한 팩이 v1 로 섭니다 / 빈 초안이 v1 로 섭니다」로 바꾼다(로케일 키 `workInstructions.add.fileFoot|blankFoot` · `jobTemplates.add.fileFoot|blankFoot`).
- 작업지시서 목록의 해시 서브라인은 #192 에서 뗐다(시안 A). **목록 `v{n}` 열 · 상세 머리 해시 · 「버전은 불변」 줄 · `ApprovalWorkflowHeader` 철거**는 S2 그대로.
- 페이지 안내 드로어(#192)의 「아직 없는 것」 절(배경 · 규약 · 작업지시서 · 작업양식)이 버전 탭 · 되돌리기 · 승인 폐지를 「준비 중」으로 적고 있다 — S2 에서 그 절을 지우고 「편집과 버전」 · 「되돌리기」 절을 시안 문구로 되살린다(로케일 `guide.pages.*`).
- 작업양식 「편집」 다이얼로그가 여전히 `MissionSkeletonEditor` 를 품는다(생성에서는 뗐다) — S2 편집 토글이 상세 카드 안으로 옮길 때 그 다이얼로그가 은퇴한다.

## 남은 것 · 인계 (#193 S2 완주)

- **배경 「편집기 열기」는 잠긴 버튼**(`background-open-editor` · 툴팁 = 사유) — TASK-175 S1 이 풀어 준다. 배경 이름 · 설명 · 조직 편집은 아직 다이얼로그(목록 행 연필 + 헤더 「편집」) — 시안엔 편집 버튼이 없고 「편집기 열기」만 있어 일괄 시안 정리 때 정한다.
- 시안 괴리 원장(일괄 정리 회차용): ① 버전 표 행 버튼 「되돌리기」(시안 「이 버전으로 되돌리기」) ② 핀 없을 때 저장 막대 제자리 안내(시안 무표시) ③ 되돌리기 결과 문구 = 서버 규칙(핀 없으면 제자리) ④ 배경 헤더 「편집」 다이얼로그 잔존 ⑤ 규약 「복제」 위치 = 속성 아래 `extra` 행(시안 = 헤더).
- 규약 · 작업지시서의 핀 기록자는 여전히 `*`(오더 축 · TASK-060/178) — 작업지시서 · 작업양식의 「핀 n → v{n+1}」 안내는 핀이 서면 그대로 산다(`useReferenceList`).

## S1 에서 S2 로 넘긴 것 (#193 · S2 에서 소화)

- `VersionTab.restoreOutcome` 은 호출자가 정한다 — 규약 · 작업지시서 = `pinNoteFor(refs, head) ? bump : inPlace` · 작업양식 · 배경 = 늘 `bump`(서버 규칙). `EditToggleBar.pinNote` 도 같은 값 — 작업양식은 `{ count: 0, next }` 로 넘겨 「저장하면 v{n+1}」.
- 배경은 `MapVersion` 칸 이름이 달라 `toVersionRow` 를 쓰지 않고 `VersionRow` 를 직접 만든다(출처 = `originOf`). 참조 n 은 배경만 솔루션 목록에서 센다(`references: null` 이면 「…」).
- `MasterDetailShell.footer` 는 스크롤 밖 고정 슬롯 — 저장 막대 말고도 쓸 수 있다. `tabs` 를 주면 헤더 밑줄을 탭 행이 겸한다.
- 규약 e2e 가 `detail-edit` · `detail-editing` · `detail-tab-*` · `edit-toggle-{bar,note,save}` · `version-restore-outcome` · `[data-version-row]` testid 를 쓴다 — 넷이 같은 이름을 쓴다.
