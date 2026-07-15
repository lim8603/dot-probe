# Design Brief — TASK-058C JIT 시안 2장 (Claude Design 핸드오프)

> Claude Design(프로젝트 "프로브")이 읽고 시안을 제작하기 위한 작업 계획서. 산출물(`.dc.html`)은 DesignSync `get_file`로 임포트되어 React+MUI로 구현된다.
> **v1 (#089)** — 058C(장비 확장·SW 패키지 뷰) 착수 직전 JIT 시안. 신규 패턴 2종만 제작한다(design_decisions §13): **J3 스키마 동적 폼** · **J4 파일 업로드+서명 검증**. 목록/편집/삭제/412 안무는 기존 CrudFormFrame(J1) 준용이라 재제작하지 않는다.

---

## 0. 제품 컨텍스트

**Probe** — AMR 관제/로봇 제어 시스템의 웹 클라이언트. 산업용 관제 도구로, 신뢰감 있고 정보 밀도 높은 전문가용 UI. 이번 2장은 화면이 아니라 **컴포넌트 단위 프레임**(CrudFormFrame·GatePanel 선례와 동일)으로, AppShell 임베드 없이 단독 제작한다.

- 디자인 시스템 = **Probe Design System**(앱 등록됨) — 색/폰트 재지정 불필요. Light + Dark 둘 다.
- 상태 변형은 별도 캔버스 나열 대신 **컴포넌트 `$preview` props 토글**로 표현(#086 정리 원칙: 컴포넌트 파일이 SSOT).
- 데모 데이터는 한국어, 도메인 값 사용.

## 1. 관통 규칙 (두 시안 공통)

- **기준정보 = "무엇이 존재하는가(정의+등록)"** — 런타임 값(사용 중/가용, 배포 진행률 등) 인라인 금지(§10.1/§11).
- 쓰기 액션은 권한 보유 상태로 그리되 버튼에 권한 주석(RBAC: 기준정보 쓰기 = Dev/Admin).
- 성공/에러 Snackbar(토스트)는 구현 몫 — 시안엔 인라인 에러/배너 상태만.
- 폼 골격(타이틀·푸터·conflict 배너·delete-confirm)은 **CrudFormFrame(J1) 준용** — 이번 2장은 J1 골격 안에 들어갈 **본문 영역의 신규 패턴**에 집중한다.

---

## 2. 시안 J3 — 장비 타입 제원 동적 폼 (`DynamicPropertiesForm.dc.html`)

**목적:** 장비(equipments) 생성/편집 다이얼로그에서 `properties` JSON을 "원시 JSON 텍스트 입력"(058A 임시) 대신 **서버가 제공하는 타입별 JSON Schema로 렌더링되는 폼 필드**로 대체하는 패턴 확정. 스키마 원천 = 서버(`GET /api/v1/equipment-types`, #089 Master 결정) — 클라는 스키마를 fetch해 폼을 생성한다.

**구성:**
- CrudFormFrame 골격의 장비 폼: 상단 고정 필드 = 이름(필수) + **장비 타입 셀렉트**(Charger/SwapStation/Shutter/Door/Conveyor/Elevator/Workstation — domain_model §3.7).
- 그 아래 **"타입 제원" 섹션**(구분선+섹션 타이틀): 선택된 타입의 스키마로 생성된 필드들. 타입을 바꾸면 이 섹션만 갈아끼워진다는 것이 시각적으로 읽혀야 함(섹션 캡션에 "장비 타입에 따라 달라집니다" 헬퍼).
- 스키마→필드 매핑 카탈로그를 데모로 시연: 문자열=텍스트 · 숫자=숫자 입력+**단위 어도먼트**(kW, mm 등) · enum=셀렉트 · boolean=스위치 · 필수 표시 `*` + 헬퍼 텍스트(스키마 description).
- **데모 스키마 = Charger**(정격 출력 kW·커넥터 타입 enum(CCS/핀 접점/무선)·지원 로봇 전압 V·자동 도킹 boolean) / **대조 타입 = Conveyor**(벨트 폭 mm·반송 방향 enum·구동 속도 m/s) — 타입 전환 시 섹션 변화를 보여주는 용도.

**상태(`$preview` props):**
| prop | 값 | 표현 |
|------|-----|------|
| `equipmentType` | charger / conveyor | 타입 제원 섹션 교체 |
| `state` | idle / invalid / no-schema | 아래 참조 |

- `invalid`: 제원 필드의 필수 누락+범위 오류 인라인 에러(스키마 유래 메시지) — 상단 고정 필드 에러와 동일한 문법.
- `no-schema`: **폴백 모드** — 해당 타입의 스키마가 없거나 기존 데이터가 스키마와 안 맞을 때: 안내 캡션("이 타입은 제원 스키마가 없어 JSON으로 직접 편집합니다") + monospace JSON 에디터(058A 현행과 동일). 스키마 모드↔JSON 모드 전환 토글은 두지 않는다(폴백은 자동).

## 3. 시안 J4 — SW 패키지 업로드 (`SwPackageUploadDialog.dc.html`)

**목적:** SW 패키지 등록 다이얼로그 — **파일 업로드 + Ed25519 서명 검증 결과 표시** 패턴 확정. 서버는 서명 검증 실패 시 등록 자체를 거부한다(BR-SOL-04) — "검증 실패했지만 저장됨" 상태는 존재하지 않는다.

**구성:**
- CrudFormFrame 골격의 등록 폼(생성 전용 — SW 패키지는 편집 없음, 재업로드=새 등록): 이름(필수) · 버전(필수, 예 `2.4.1`) · 대상 장치 타입 셀렉트(서버/로봇 컨트롤러/충전기 펌웨어 등).
- **파일 드롭존**: 드래그앤드롭+클릭 선택. 선택 후 = 파일명·크기(예 `probe-agent_2.4.1.bin · 48.2 MB`) + 제거 버튼. 최대 256 MB 캡션.
- **서명 입력**: hex 서명 문자열 입력 필드(monospace) — "패키지 빌드 시 발급된 Ed25519 서명" 헬퍼. 서명 없이는 등록 불가(필수).
- 업로드 결과 영역: 검증 통과 시 = 성공 배너 + **SHA-256 해시(축약 8자리+복사 아이콘)** + "서명 검증됨" 칩. 실패 시 = 에러 배너 "서명 검증에 실패했습니다 — 패키지가 등록되지 않았습니다(BR-SOL-04)" + 재시도 안내.

**상태(`$preview` prop `state`):**
| state | 표현 |
|-------|------|
| `idle` | 빈 폼 + 드롭존 |
| `file-selected` | 파일 선택됨 + 서명 입력됨, 등록 버튼 활성 |
| `uploading` | 진행 표시(불확정 프로그레스 — 대용량 업로드) + 폼 비활성 |
| `verify-failed` | 서명 검증 실패 배너(에러) — 파일/서명 유지된 채 수정 유도 |
| `success` | 성공 배너 + 해시 + 검증 칩 (닫기 유도) |

---

## 4. 산출물 규격

- 파일 2개: `DynamicPropertiesForm.dc.html` · `SwPackageUploadDialog.dc.html` — 컴포넌트 단독 프레임(AppShell 없음), light/dark.
- 이후 React+MUI 구현이 시안과 시각적으로 일치해야 함. 상태 변형은 `$preview` props로.

## 5. 참조

- [design_brief_058A.md](design_brief_058A.md) J1 CrudFormFrame(폼 골격 준용) · J2 VersionLineagePanel(SW 계보 — 구현은 후속)
- [ui_spec.md](ui_spec.md) §3.1.1(장비·SW 행) · §7.3~7.4(폼·낙관적 잠금) / [ia_map.md](ia_map.md) §6
- [design_decisions_solution_client.md](design_decisions_solution_client.md) §10(패턴 카탈로그) · §11(런타임 배제) · §13(JIT 원칙)
- domain_model §3.7(EquipmentType 7종·EquipmentProperties=타입별 JSON) · BR-SOL-04(서명 검증)
- 서버 현행: `servers/solution/src/entities/sw_packages.rs`(multipart 업로드·Ed25519·SHA-256·256 MiB 상한)
