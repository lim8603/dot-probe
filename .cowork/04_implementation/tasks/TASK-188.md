# TASK-188 — 기준정보 CRUD · UX 정합 (🧭 2026-09-15)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#204) — S1 · S2 · S3 · S4 · S5(🧭 운반물 원장) 로컬 게이트 그린.** 미룬 것 = 6차 g(배경 버전 탭 「편집」 = TASK-175 S1 뒤) · SW 지원 OS 배너(서버 집계 = B67) · 9/21 CI 풀런 |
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
| S2 | **화면** — 행 `trash` 아이콘(배경 · 작업지시서 · 작업양식 · 사용자 · 설비 개체) · 타입(모델) 띠 「삭제」(설비 · 로봇 · 운반물) · RBAC = 권한 × 역할 행렬 한 표 · 폼 컨트롤 한 키(`OrgCombo` 높이 · 반경) | **Done (#203 · #204)** — 5차 a~h · 6차 8건(#203 기록) · RBAC 행렬 · `OrgCombo`(#204 S3 기록) |
| S3 | **액션 버튼 규칙 · 색 규칙 대조** — 기준정보 10장을 두 표(행 안 = 아이콘 28 · 머리 = 텍스트 외곽선 · 칸 머리 주 액션 = 채운 primary / 색 = 뜻 넷)와 대조해 어긋난 곳을 고친다 | **Done (#204)** — 아래 S3 기록 |
| S4 | 게이트 | **Done (#204)** — tsc/eslint 0 · vitest 310 · e2e 8 스펙(robots · payloads · equipments · work-instructions · job-templates · users · protocols · backgrounds) 통과 · 스크린샷 5 실측 · 서버 변경 없음 |
| S5 | **🧭 운반물 원장의 값을 읽히게**(2026-09-17 디자인 마스터 요청 · 같은 판 반입) — 목록 「규격」 → 「치수(mm)」 · 「중량(kg)」 두 열 · 치수 편집 `mm` 꼬리 걷고 라벨이 단위 · 「액션」 가운데 | **Done (#204)** — 아래 S5 기록 |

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

## 6차 반영 (#203 · 🧭 6차 마스터 수정 재발급판 2026-09-17) — S2 · S3 에 얹는 목록

`design/design-context.md` 맨 아래 🧭 6차 항목(요청 23건)이 출처다. 규칙 셋 = **「액션」 열 머리** · **지울 수 없는 행 = 아이콘 보이고 끔 + 사유 툴팁**(5차 a 의 「자리 비움」 **되돌림**) · **값마다 맞는 입력기**. 요청 9(행 클릭 복구) · 11(이중선) · 열 간격 손질은 시안 결함이라 구현 대상이 아니다.

| # | 무엇 | 화면 |
|---|---|---|
| a ✅ #203 | 원장 목록 마지막 열 머리 = **「액션」**(조직 · 로봇 모델 · 설비 타입 · 규약 · 운반물 타입 · 작업지시서 · 작업양식 · SW 계열 · 릴리즈) — `CrudTable` 행 액션 열 `headerName` 한 곳 | `CrudTable` |
| b ✅ #203(5차 a 의 「자리 비움」 되돌림 · `deleteHiddenRow` 은퇴) | 지울 수 없는 행(시스템 제공 · 「전체 타입」) = **꺼진 휴지통 + 사유 툴팁** — `deleteHiddenRow` 소비처 넷(설비 타입 · 로봇 모델 · 운반물 타입 · 규약)을 `deleteBlockedReason` 으로 · 사유 낱말 로케일 3벌 | Equip · Robot · Payload · Protocol |
| c ✅(구현 = DataGrid `minWidth` + 가로 스크롤 그대로 · 안내 줄은 구현에 없었음) | 로봇 개체 표 — 칸 최소폭 + 표 가로 스크롤(머리 · 행 같은 폭) · 개체 추가 「기본값은 설정에서 바꿉니다」 줄 제거 | `RobotInstancePanel` |
| d ✅ #203(`SeedNodePicker` — 편집만 · `placements` → `useOverlayDocument` · 추가는 직접 입력) | 로봇 개체 **편집**에 노드 콤보(`placements` 1 = 그 솔루션 오버레이 노드 · 여럿 = 솔루션 고르기 앞에 · 0 = 직접 입력) → 고르면 x · y 채움 · 손 고침 = 「직접 입력」 · **추가**는 직접 입력만(계약 답) | `RobotInstancePanel` |
| e ✅ #203(단 라벨 2단 이상은 `PortLayout` 이 이미 그랬음) | 모델 추가 다중 적재 — 「n칸 · r×c · 1단」 요약 · 「1단」 라벨 · 「칸을 누르면 …」 안내 **셋 제거** · 단 라벨은 2단 이상만 · 칸 고른 뒤 **선택 해제 ✕** | 셀 격자(로봇 모델 · 설비 타입 공용이면 둘 다) |
| f —(구현에 「전체 타입」 보기가 없다 — 개체 패널은 타입 아래에 선다 · 대상 아님) | 설비 속성의 「타입」 행을 걷고 **타입 정보 배너**(「전체 타입」 보기에서 고른 개체의 타입) | `EquipmentsView` |
| g → TASK-175 뒤(배경 에디터가 없어 「편집」 열 자리가 아직 없다 · `rollback` 은 5차 g ✅) | 배경 버전 탭 「편집」 = **`edit` 아이콘 버튼 28×28**(되돌리기 `rollback` 은 5차 g ✅) | 배경 `VersionTab` |
| h ✅ #203(순서 W · D · H · mm 꼬리 · 라벨 규칙 다섯 = D5 목록 기존 · 핸들링 = `SuggestField` 기존 · `PayloadInstancePanel` 교체 후보 순서도) | 운반물 편집 — 치수 **W · D · H 세 칸**(W=`width_mm` · D=`length_mm` · H=`height_mm` · mm 꼬리) · 중량 숫자 + kg · 핸들링 · 라벨 규칙 = `SuggestField`(사이트 값 + 직접 입력 — 시안 정정 청함) | `PayloadsView` |
| i ✅ #203 | 작업지시서 · 작업양식 추가 세그먼트 = **「빈 초안」 · 「빈 골격」이 왼쪽 · 기본값** | `WorkInstructionsView` · `JobTemplatesView` |
| j ✅ #203(「합집합」 줄은 구현에 없었음 · 서명 열 = 상수 체크(BR-SOL-04) · 상태 아이콘 = `SW_STATE_ICON`) | SW — 패키지 목록 **「분류」 열 제거**(배너가 든다) · 지원 OS 「합집합」 근거 줄 제거(구현에 있으면) · 릴리즈 「서명」 = `check-circle`(일부 미검증 `alert-triangle`) · 인스턴스 「상태」 = **아이콘 다섯 + 낱말 툴팁**(`play-circle` · `stop-circle` · `alert-triangle` · `plug-off` · `help-circle`) · 필터 콤보는 낱말 | `SwPackagesPanel` · `SwReleasesPanel` · `SwInstancesPanel` |
| k ✅ #203(`PlayCircle` · `StopCircle` · `PowerOff` 추가 · 나머지 넷 재사용) | `icons.ts` — §19 새 이름 넷 배럴 확인(`CheckCircleOutlined` · `PlayCircleOutlineOutlined` · `StopCircleOutlined` · `PowerOffOutlined`) | `icons.ts` |

계약 셋 + 되물음 답(#203 📥 2026-09-17)은 창구에 적었다 — 노드 목록 = 오버레이 API 있음(개체는 솔루션에 속하지 않아 추가는 직접 입력) / 개체 편집 = `PUT /robot-instances/{id}` 있음 / 핸들링 = 고정 목록 없음(`field-values`) · 라벨 규칙 다섯 = 클라이언트 D5 목록이 이미 같음 / 분류 = `server · robot_controller · charger_fw`. **서버 변경 없음.**

### S2-c 기록 (#203 · 6차 a · b · d · e · h · i · j · k)

- `CrudTable` 행 액션 열 머리 = `action.actions`(「액션」 3벌) · `deleteHiddenRow` 프롭 은퇴 — 소비처 넷(설비 타입 · 로봇 모델 · 운반물 타입 · 규약)이 `is_system` 을 `common.deleteBlocked.system` 사유로 돌린다.
- `RobotInstancePanel` `SeedNodePicker` — 편집 중인 행의 `placements` 가 하나면 그 솔루션 오버레이의 노드(`id · label (x, y)`), 여럿이면 솔루션 콤보 먼저 · 고르면 `seed_x` · `seed_y` 채움(θ 그대로) · 손 값이 어느 노드와도 다르면 「직접 입력」.
- `CellArrayField` — 요약 줄(「n칸 · r×c · 1단」)을 걷고 「자리 없음」 · 「비활성 n」 만 남김 · 선택 칩 옆 ✕(`cellArray.deselect`) · 로케일 `summary` · `summaryList` · `pickHint` · `pickHintPort` 은퇴.
- 운반물 — `DIM_KEYS = [width, length, height]`(W · D · H) · 라벨 `length_mm` = D · 세 칸 mm 꼬리 · `formatDims` · `formatSpec` · 교체 후보 메타가 같은 순서.
- 작업지시서 · 작업양식 추가 = 「빈 초안」 · 「빈 골격」이 왼쪽 · 기본값(배경 추가는 파일이 먼저 — 6차 범위 밖).
- SW — 패키지 목록 「분류」 열 제거(필터 콤보는 남김) · 릴리즈 「서명」 열 = `CheckCircle` + 툴팁 「검증됨」 · 개체 「상태」 = 아이콘 다섯 + 툴팁(`SW_STATE_ICON` · 색은 `SW_STATE_COLOR` 그대로 · 필터 콤보는 낱말).
- e2e 갱신 5 — 규약 시스템 행 휴지통 = 보이되 꺼짐 · 셀 격자 문구 「비활성 1」 · 운반물 W · D · H 입력 · `length_mm: 300` · 임포트 스펙은 파일 라디오를 먼저 누른다.
- 게이트: tsc/eslint 0 · vitest 310 · e2e robots · equipments · protocols · payloads · job-templates · work-instructions 통과. ⚠ `sw-packages.spec` 은 준비 단계(`POST /sw-packages` = Developer 전용)에서 admin 403 — 스펙 결함 · 코드 무관 → B65. 서버 변경 없음.

### S3 기록 (#204 · 두 표 대조 + S2 잔여)

- **행 액션 한 벌 = `RowIconButton`**(`components/CrudTable/RowIconButton.tsx` — 28×28 · 테두리 1px · radius 4 · 툴팁 = 이름 · `tooltip` 으로 막힌 사유). 소비처 = `CrudTable` 행 편집 · 삭제 · `EquipmentUnitCard` 교체 · 편집 · `VersionTab` 되돌리기 · 로봇 「소프트웨어에서 관리」 · 스텝 편집기 둘(위 · 아래 · 삭제). MUI `IconButton size="small"` 30px 이 곳마다 달랐고 툴팁이 없는 자리가 있었다.
- **「교체」 = `swap` 아이콘**(icon-map §15 — #195 A 판의 글자 버튼을 되돌림) — 로봇 「모델 교체」 · 운반물 「타입 교체」 가 따로 세운 `_swap` 열(108px 글자 버튼)을 걷고 `CrudTable` 의 새 `rowActions` 슬롯으로 「액션」 열 안에 편집 · 삭제 앞에 선다. 열 폭 = 24 + 32 × 아이콘 수.
- **머리 글자 버튼 = 회색 외곽선** — 시안 `outlineBtn` · `typeEditTextBtn` 은 `textMute` + `border` 인데 MUI `outlined` 기본은 primary 파랑이었다(색 규칙 위반 · 주 액션과 헷갈림). 테마 `MuiButton.variants` 에 `outlined + inherit` = `text.secondary` · `divider` 한 벌을 세우고, 머리의 「편집」(`MasterDetailShell` 둘) · 「비밀번호 변경」 · 「잠금 해제」 · 규약 「복제」 · 배경 「편집기 열기」 · 「다시 검색」 · SW 드릴 다섯 · 「내보내기」 둘(text → outlined) 을 `color="inherit"` 로. **「새 버전 발행」 = 채운 primary**(표 「파일로 새 버전」). 「계정 잠금」 은 error 그대로.
- **작업지시서 삭제 = 목록 행 휴지통**(5차 a) — 상세 머리의 error 글자 「삭제」 와 그 확인 다이얼로그 · `remove` · `onDeleted` 프롭을 걷고 `WorkInstructionsView` 가 행에서 `ConfirmDeleteDialog` 를 직접 세운다(SwPackages 관용구 — 상세 GET 이 중첩 `PackDetail` 이라 `useCrudEditDialog.openDelete` 는 행이 아닌 것을 지우려 했다 · e2e 가 잡음). 핀한 솔루션이 있으면 꺼진 휴지통 + 사유(`referencedHint`).
- **RBAC = 권한 × 역할 행렬 한 표**(`UserPermissionMatrix`) — 열 = 사다리 오름차순(오퍼레이터 → 개발자 · `ROLE_LADDER` 뒤집기) · 이 사용자 열 = primary 6% 바탕 + 「이 사용자」 칩 · 허용 = 「허용」(이 사용자 열은 success 알약) · 아니면 「—」(aria = 「거부」). 행 = `Permission` 유니언 **전건 16**(`satisfies Record<Permission, string>` 라 빠지면 컴파일이 막는다 — 종전 10행은 「전건」 주석과 달리 developer 전용 둘 · `fleet:override` 등 여섯이 빠져 있어 개발자 열과 관리자 열이 같아 보였다). 로케일 3벌 = `users.rbac.permission` · `thisUser` · 권한 라벨 여섯.
- **`OrgCombo` 한 키 = 변경 없음** — 시안은 `OrgCombo` 에 높이 · 반경 프롭을 더해 폼과 맞췄지만 구현의 `OrganizationSelect` · `ManufacturerSelect` 는 이웃 칸과 같은 `TextField size="small"` 이라 이미 한 키다. 규칙 36 의 콤보 v 왼쪽은 속성 행(`CardRow` · `editorCards` · `portFields`) 규칙이고 다이얼로그 · 편집 폼의 다른 셀렉트도 쓰지 않으므로 조직 콤보만 바꾸지 않는다.
- **설비 타입 추가 다이얼로그 폭 = 구현에 결함 없음**(스크린샷 실측) — 시안 쪽 결함(상세 화면의 20px 들여쓰기가 다이얼로그에 겹침)이었다. `FormDialogFrame` 의 `DialogContent` 하나뿐이라 격자 · 스테퍼 · 치수 세 칸이 양옆에 가득 찬다.
- 규칙 38 · 39 를 `frontend_ux_conventions.md` 에 세움(두 표를 한 줄로). e2e `work-instructions.spec` 삭제 단계를 행 휴지통으로. 서버 변경 없음.

### S5 기록 (#204 · 🧭 운반물 원장 — 디자인 회신 반입과 같은 세션)

- 목록 `_spec`(「규격」 = `400×300×150 mm · 12 kg`) → **`_dims` 「치수(mm)」 + `weight_kg` 「중량(kg)」** — 값에서 단위를 빼고(`formatSpec` 은퇴 · `formatDims` 도 꼬리 없음) 중량은 우측 정렬 · 둘 다 `tabular-nums`. 로케일 `payloads.columns.spec` 은퇴 · `dimensions` 신설 · `weight` 「중량(kg)」 · `payloads.detail.dimensions` 「치수(mm)」 3벌.
- 치수 세 칸(카드 편집 · 추가 다이얼로그)의 `mm` endAdornment 를 걷었다 — 라벨 「치수(mm)」 가 단위를 든다(축 태그 W · D · H 는 로케일 그대로 · 추가 다이얼로그는 caption 한 줄이 라벨). 중량은 kg 꼬리 그대로(🧭).
- **「액션」 열 = 제목 · 아이콘 가운데 정렬**(`CrudTable` `align` · `headerAlign` + 셀 `justifyContent`) — 운반물만이 아니라 전 목록(교정은 일반화).
- **속성 라벨 대문자 변환 걷음**(`MasterDetailShell` attributes `textTransform: uppercase` 은퇴) — 스크린샷에서 「치수(MM)」 로 찍혔다. 🧭 「소문자 · 대문자 변환 없음」 · 시안 `attrKey` 도 변환이 없다. 전 상세 카드 공통.
- 구현 대상 아님: 「인스턴스」 열(구현 목록에 원래 없음 · 수는 상세 머리 배지) · 속성 넷 한 줄(구현은 속성 행 규칙 36 · 순서는 같음).
- 게이트: tsc/eslint 0 · vitest 310 · e2e payloads · robots 통과(목록 + 상세 값 둘 = `toHaveCount(2)`) · 스크린샷 2(편집 카드 · 추가 다이얼로그). 서버 변경 없음.
