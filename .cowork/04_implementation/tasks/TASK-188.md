# TASK-188 — 기준정보 CRUD · UX 정합 (🧭 2026-09-15)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#203) — S1 Done · S2 = 5차 a~h Done(c · f · g · h 는 계약 있는 범위까지) · 남은 것 = i 포트 격자 폭 · RBAC 행렬 · `OrgCombo` 한 키 → S3** |
| 담당 | Forge + Lux |
| Milestone | MS-007 |
| Intent | INT-003 |
| 유래 | `design/design-context.md` §🧭 기준정보 UX 통일 · CRUD 점검 + 구현 📥(#201) |

## 실사 (#201)

| 무엇 | 실측 |
|---|---|
| 설비 타입 삭제 | 시스템 행 409 · 개체 있음 409(개체 수) |
| 로봇 모델 · 운반물 타입 삭제 | 시스템 행 409 · 개체 있음 = FK 23503 → **일반 422** · 로봇 모델은 솔루션 배정(JSON)이 가리켜도 지워진다 |
| 배경 삭제 | 버전 · 발행 작업 · 월드팩 CASCADE · 솔루션 핀 409 · **버전 폴더 파일은 남는다** · 목록 행에 참조 솔루션 수 없음 |
| 사용자 삭제 | 이미 있다(논리 삭제 · 자기 자신 · 마지막 관리자 409) |
| 패키지 | 보관 없음(두지 않기로 확정 · Master #201) · 편집 · 삭제 있음 |
| 치수 | `width_mm` · `depth_mm` · `height_mm` 이미 있음 |

## 슬라이스

| # | 무엇 | 상태 |
|---|---|---|
| S1 | **삭제 계약** — 로봇 모델 · 운반물 타입 = 설비 타입과 같은 409(개체 수) · 로봇 모델은 솔루션 배정 참조도 409 · 배경 삭제가 버전 폴더를 치운다 · 배경 목록 행에 참조 솔루션 수 | **Done (#203)** — 0069 `maps_rows` 뷰(`solution_count` · 정렬 가능) · `maps` 는 뷰를 읽고 표에 쓴다 · 삭제 뒤 `<root>/maps/<id>` 폴더 회수(경고만) · 로봇 모델 409 둘(개체 수 · `robot_assignments` JSON 참조 솔루션 수 — FK 없는 자리) · 운반물 타입 409(개체 수) · 테스트 `delete_contracts.rs` 3 · openapi + generated.ts 재생성 |
| S2 | **화면** — 행 `trash` 아이콘(배경 · 작업지시서 · 작업양식 · 사용자 · 설비 개체) · 타입(모델) 띠 「삭제」(설비 · 로봇 · 운반물) · RBAC = 권한 × 역할 행렬 한 표 · 폼 컨트롤 한 키(`OrgCombo` 높이 · 반경) | Planned |
| S3 | **액션 버튼 규칙 · 색 규칙 대조** — 기준정보 10장을 두 표(행 안 = 아이콘 28 · 머리 = 텍스트 외곽선 · 칸 머리 주 액션 = 채운 primary / 색 = 뜻 넷)와 대조해 어긋난 곳을 고친다 | Planned |
| S4 | 게이트 | Planned |

## 5차 반영 (#203 · 🧭 5차 마스터 수정 + 요청 19 정정 3 · 8) — S2 · S3 에 얹는 목록

`design/design-context.md` 맨 아래 🧭 5차 항목 + §🎨 「승격」 메뉴를 걷는다 의 ⚠ 정정 표가 출처다. **S2 의 「타입(모델) 띠 「삭제」」 줄은 이 표의 a 로 대체된다.**

| # | 무엇 | 화면 |
|---|---|---|
| a ✅ #203 | **원장 삭제 = 목록 행 끝 `trash` 28×28 하나** — 설비 타입 · 로봇 모델 · 운반물 타입 · 규약 · SW 계열 · 릴리즈 · 조직. 띠 머리(상세 머리)에는 「편집」만. 막힌 삭제 = 색 걷고 **사유 툴팁**(색 단독 금지) · 시스템 제공 · 「전체」 행 = 비활성 버튼이 아니라 **자리만 비움** | Equip · Robot · Payload · Protocol · SwPackage · Org |
| b ✅ #203 | 승격 게이트 탭 — 「이 솔루션은 이미 라이브입니다 —」 문장을 걷고 **「아래는 올라올 때의 판정 기록입니다」만**(라이브 표시는 제목 옆 하나 · P3) | `PromotionGatePanel` |
| c ✅ #203(이름만 — 릴리즈 핀이 없어 버전은 못 적음) | 게이트 대상 요약 = 배경 **「이름 · v」**(해시 걷음) · 오버레이 **노드 · 링크 · 영역 · 설비 넷** · 소프트웨어 **「이름 v」** | `PromotionGatePanel` |
| d ✅ #203 | 솔루션 목록 행 「복제」 = `copy` 아이콘 버튼 28(툴팁) | 솔루션 목록 |
| e ✅ #203 | 관제 「지금 꺼진 것」 = **되감기 줄 라이브 배지 옆 알약 버튼**(「비활성화 n건」 주황 실선 / 0 = 「설계값 그대로」 회색 점선 · 높이 25 · radius 13) + **위로 뜨는 팝오버**(행마다 「되돌리기」). 맵 좌하단 배지는 걷는다. 관제 화면이지만 한 조각이라 여기서 함께 | `FleetMap` · `OffObjectsBadge` |
| f ✅ #203(영역 · 본 시각 — 든 로봇 · 적재 자리 · 라이브 점 = TASK-169 뒤) | 운반물 개체 「운영」 열 → **「위치」 값**(영역 · 든 로봇 · 본 시각 — 지금 있는 셋 · 적재 자리 · 라이브 점은 TASK-169 뒤 `*`) · 인스턴스 추가 「기본값은 설정에서 바꿉니다」 줄 제거 | `PayloadMasterDetail` |
| g ✅ #203(수 = 머리 · `rollback` 아이콘 · 발 띠 · `min-height` 는 구현에 없던 것) | 규약 구성 탭 — 수를 **판 머리**가 든다(「단계 시퀀스 · n단계」 · 「신호 · 비트 자리 · 신호 n」) · 발 띠 제거 · `min-height` 풀어 내부 스크롤 없음 · 버전 탭 되돌리기 = **`rollback` 아이콘**(작업양식도) | `ProtocolMasterDetail` · `JobTemplateMasterDetail` |
| h ✅ #203(분류를 제조사 옆으로 · 지원 OS 는 계열 행에 없어 서버 집계 뒤 · 편집 폼은 이미 제조사 · 분류) | SW 패키지 배너 = **제조사 · 분류 · 지원 OS** 순 · 「편집」이 여는 것 = 제조사 · 분류(**지원 OS 는 유도값 — 읽기**, 시안 정정 청함) | `SwPackageMasterDetail` |
| i (줄 제거 ✅ · 개체 「편집」 = 소유 조직 이미 폼에 있음 ✅ · 포트 격자 폭 → S3) | 작업양식 추가 「임포트한 골격이 v1 로 섭니다」 줄 제거 · 설비 타입 추가 다이얼로그 포트 격자 · 행 목록 · 속성 카드 **양옆 가득** · 설비 개체 「편집」이 여는 칸 = 「소유 조직」 | `JobTemplate` · `Equip` |
| j | `icons.ts` 배럴 — `copy` = `ContentCopy` · `rollback` = `Restore`(`RestoreOutlined`) **둘 다 이미 있다** · 화면이 그 이름을 쓰면 된다 · §18 「위치」 열 `monitor` · `eye` 자리 없음 | `icons.ts` |

계약 셋 답(#203 📥)은 창구에 적었다 — 운반물 `last_seen` 셋 있음 · 둘 없음(TASK-169 뒤) / 분류 = 선언값 · 지원 OS = 유도값 / 소유 조직 = `PUT /equipments/{id}` 있음. **서버 변경 없음.**

### S2-a 기록 (#203)

- 공용 `CrudTable` 에 `deleteHiddenRow`(자리 비움) · `deleteBlockedReason`(비활성 + 툴팁 사유) 두 프롭 — 설비 타입 · 로봇 모델 · 운반물 타입 · 규약 네 목록이 쓴다(시스템 행 = 비움 · 개체/솔루션/참조 수 = 사유).
- 그 사유를 목록 행이 알도록 **0070 `robot_model_rows`(`instance_count` · `solution_count`) · `payload_rows`(`instance_count`)** 뷰 — 설비 타입 `equipment_type_rows` · 배경 `maps_rows` 와 같은 관용구. 삭제 핸들러도 이 행을 읽는다.
- 상세 머리의 글자 「삭제」 걷음 = 조직 · 규약 · 작업양식(규칙 「머리에는 편집만」 일반 적용). e2e `protocols.spec` 두 곳을 행 휴지통으로 갱신.
- 로케일 `common.deleteBlocked.{instances,solutions}` 3벌 · 게이트 `transitionAlreadyLive` 문장 축소 · 작업양식 `fileFoot` 삭제.
- 게이트: solution 스위트 전체 통과 · clippy 0 · tsc/eslint 0 · vitest 310 · e2e 8 스펙 20/20.

### S2-b 기록 (#203 · c · e · f · g · h)

- **e** `RewindBar` 에 `data-rewind-off-slot` 자리 · `OffObjectsBadge` 가 `createPortal` 로 들어감(바는 라이브 프레임 뒤에 서므로 `useSyncExternalStore` + `MutationObserver` 로 자리를 찾음 · 바가 없으면 옛 자리) · 「비활성화 n건」 주황 실선 / 「설계값 그대로」 회색 점선 · 스크린샷으로 자리 확인.
- **c** `PromotionGatePanel` 이 `useOverlayDocument` 로 노드 · 링크 · 영역 · 설비 넷을 세고, `swPackages`(상세가 게이트 탭에서도 사전을 읽음)로 핀한 패키지 이름을 적는다. 배경 「이름 · v」 는 이미 그 꼴(해시 없음).
- **f** `_runtime` 링크 열 → `_location` 값 열(영역 id · 「마지막 {{time}}」 · 없으면 「위치 미확인」) · `InstanceRuntimeLink` 임포트 제거 · e2e payloads 갱신.
- **g** `VersionTab` 되돌리기 = `Restore` 아이콘 버튼 + 툴팁 · `ProtocolBodyEditor` 방향 머리에 「신호 n」 · 격자 머리에 「n단계」.
- **h** 배너 속성에 「분류」를 제조사 다음에.
- 게이트: tsc/eslint 0 · vitest 310 · e2e fleet-monitor 28 · payloads · protocols · solutions · backgrounds · job-templates · work-instructions 18.
