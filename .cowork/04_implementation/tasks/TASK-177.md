# TASK-177 — 공통 버전 모델 UX (배경 · 규약 · 작업지시서 · 작업양식, ADR-065)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#189)** — 디자인 B 회신 반입 완료(2026-09-06). 착수 = TASK-176 사용자 슬라이스 뒤 |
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
| S0 | 서버 계약 정합 — 넷 공통 버전 행 `{version, published_at, published_by, origin, referenced_by}`(**#190 ADR-065 Amendment 1 — 설명 칸 없음 · 출처 = 저장/복원(원본 버전)/임포트**) · restore 3종(본문 없음 · 확인만) · 작업지시서 승인 철거(마이그레이션) · 작업양식 스냅샷 · openapi 재생성 | Planned |
| S1 | 화면 공통 조각 — `VersionTab`(표 + 되돌리기 다이얼로그) · `EditToggleBar`(저장 막대 · 핀 안내) · 상세 카드 탭 둘 | Planned |
| S2 | 넷 화면 정합 — 규약(잠금 씌우기 · 편집 밖 값 한 줄) · 작업지시서(승인 어휘 전부 제거 · 목록 `v{n}`) · 작업양식(「새 버전」 제거 · 버전 탭) · 배경(「버전 비교」 → 「편집기 열기」 · 표 형식) · e2e | Planned |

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
- 작업양식 「편집」 다이얼로그가 여전히 `MissionSkeletonEditor` 를 품는다(생성에서는 뗐다) — S1 편집 토글이 상세 카드 안으로 옮길 때 그 다이얼로그가 은퇴한다.
