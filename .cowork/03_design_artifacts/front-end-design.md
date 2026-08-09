# Front-end Design Reference


---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 용도 | ui_spec.md 보완 — 실제 화면 구성의 레퍼런스 및 Probe 적용 가이드 |
| 작성일 | 2026-04-03 |

---

## 1. 스크린샷 분석

### 1.1 로그인 화면 (이미지.png, 이미지 (1).png)

**구성:**
- 중앙 정렬 카드 레이아웃 (로고 + ID + Password + Login 버튼)
- 하단 접이식 "Server Information" 패널 (서버 주소 설정)
- 라이트/다크 모드 양방향 지원

**특징:**
- 매우 단순한 구성, 불필요한 요소 없음
- 서버 정보 접이식 패널은 온프레미스 배포 시 서버 주소를 사용자가 입력하는 패턴

**Probe 적용:**
- 동일한 중앙 카드 레이아웃 유지
- Server Information 패널은 Probe에서도 필요 (온프레미스, 솔루션 관리 서버 / 관제 서버 주소 설정)
- 라이트/다크 모드 전환 지원

---

### 1.2 솔루션 관리 뷰 (이미지 (2).png, 이미지 (3).png)

**레이아웃:**
```
┌──────────────────────────────────────────────────────────────┐
│  상단 바 (FLEET SOLUTION 로고, 버전, 시간, 아이콘 메뉴)        │
├────────┬──────────┬──────────────────┬───────────────────────┤
│        │          │                  │                       │
│ Left   │ Solution │  Solution Tree   │  Solution Detail      │
│ Nav    │ List     │  (트리 구조)      │  (속성 + 맵 미리보기)  │
│        │ (카드)   │                  │                       │
│        │          │                  │                       │
└────────┴──────────┴──────────────────┴───────────────────────┘
```

**구성 요소:**
- **Left Nav** (좁은 세로 메뉴): Solution, Reference (Robot/Model/Work/Goal/Layout), Software, User, History, FleetStudio, 설정
- **Solution List**: 카드 형태 (이름, 생성일, 수정일, 상태 Chip "Ready", Description 태그)
- **Solution Tree**: 트리 구조 (FirstSampleSolution → Fleet Management Server → Test Map → Equipment (Charger/Load/Unload/Conveyor/etc.))
- **Solution Detail**: 오른쪽 패널 (Solution Name, Description, Fleet Management URL, Running State, Schema Revision, Localization Data + 맵 미리보기)
- 라이트/다크 모드 모두 표시

**특징:**
- 3컬럼 구조 (List + Tree + Detail)가 핵심 패턴
- Solution Tree에서 설비 목록이 계층적으로 표시됨
- 맵 미리보기가 Detail 패널 하단에 포함

**Probe 적용:**
- 3컬럼 구조 차용 (솔루션 목록 + 구성 트리 + 상세/미리보기)
- Solution Tree → Probe에서는 솔루션 구성 요소 (Layout, Robot 배정, Policy, SW) 트리
- 맵 미리보기 유지 (World Pack 렌더링)

---

### 1.3 기준정보 관리 — 로봇 레퍼런스 (이미지 (4).png, 이미지 (5).png)

**레이아웃:**
```
┌──────────────────────────────────────────────────────────────┐
│  상단 바                                                      │
├────────┬───────────────────────────────┬─────────────────────┤
│        │                               │                     │
│ Left   │   DataGrid                    │   Detail Panel      │
│ Nav    │   (Robot Reference Previews)  │   (Robot Reference  │
│        │                               │    Detail)          │
│        │   로봇 목록 테이블              │   속성 폼           │
│        │                               │                     │
└────────┴───────────────────────────────┴─────────────────────┘
```

**구성 요소:**
- **DataGrid**: Robot Name, Model Name, Robot Type, Driving Type, Navigation Flag, 수정일 컬럼. 상단 검색바, Delete/Copy/Create 액션 버튼
- **Detail Panel**: 오른쪽 고정 패널. Robot Name, Model, Description, Robot Type (드롭다운), Kinematic Flow, Driving Type, Navigation Flag, Robot Size, Overall Size(W/L/H), Robot Weight, Max Payload Weight, Max Loaded Count, Rotation Center(X/Y), Max Speed, Max Acceleration
- 행 선택 시 Detail Panel에 해당 로봇 정보 표시

**특징:**
- **Master-Detail 패턴**: 왼쪽 목록 + 오른쪽 상세 — CRUD의 핵심 UX
- Detail Panel이 폼으로 바로 편집 가능 (Save 버튼)
- 다크 모드에서 DataGrid 가독성 양호

**Probe 적용:**
- 동일한 Master-Detail 패턴을 모든 기준정보 CRUD에 적용
- 로봇 모델: Capability 편집 (Chip + Autocomplete) 추가

---

### 1.4 관제 뷰 — Fleet Management (이미지 (6).png, 이미지 (7).png)

**레이아웃:**
```
┌──────────────────────────────────────────────────────────────┐
│  상단 바 (FLEET MANAGEMENT, SOLUTION 관제, 버전, 시간)         │
├──┬───────────────────────────────────────────┬───────────────┤
│  │                                           │               │
│ T│          실시간 2D 맵                      │  Right Panel  │
│ o│          (CAD 배경 + 로봇 + Zone + Route)  │  Order 현황   │
│ o│                                           │  Robot 현황   │
│ l│                                           │  작업 목록     │
│ b│                                           │               │
│ a│                                           │               │
│ r│  ┌─────────────────┐                      │               │
│  │  │ Robot 2          │                      │               │
│  │  │ X ··· ETC 50% Dis│                      │               │
│  │  └─────────────────┘                      │               │
├──┴───────────────────────────────────────────┴───────────────┤
```

**구성 요소:**
- **Left Toolbar** (아이콘 세로): 줌 도구, 레이어 토글, 맵 조작 도구
- **맵 영역**: CAD 도면 배경 위에 로봇 아이콘(방향 화살표, 상태 색상), Zone 하이라이트(파란 반투명 영역 "STK #2-1", "STK #2-2"), Route Graph(녹색 화살표 경로), 설비 아이콘
- **로봇 팝업**: 맵 위 로봇 클릭 시 하단 팝업 (Robot 2, Error/ETC/50%/Disconnected 상태)
- **Right Panel**: 
  - Order 현황 (Accepted 2건, Assigned/Unassigned 건수)
  - Robot 현황 (Ready 1, Mission 0, Charge 1, Error 1)
  - 탭 (Order / Mission / Robot)
  - 작업 목록 (Work InProgress 1, Move Pending 2, Transport Created 3)
- 라이트/다크 모드 양방향

**특징:**
- **맵 중심 레이아웃** — 화면의 70~80%가 맵
- Right Panel은 요약 카드 (숫자 강조) + 탭으로 상세 전환
- 로봇 팝업이 맵 위에 직접 표시 (모달 아님)
- Zone이 반투명 폴리곤 오버레이로 명확히 구분
- Route Graph가 방향 화살표로 시각화

**Probe 적용:**
- 맵 중심 레이아웃 그대로 차용 (맵 70%+ 비율)
- Right Panel 구조 유사하게 적용 (Order/Mission/Robot 탭 → Probe: Order/Mission/Robot + KPI/Traffic/Charging)
- 로봇 팝업 → 클릭 시 주행 뷰 진입 옵션 추가
- **추가 기능**: Live Rewind 컨트롤 (하단 또는 맵 위 오버레이), KPI Gauge
- Zone 오버레이 색상 코딩 (점유 상태별)

---

### 1.5 레이아웃 편집기 — Fleet Studio (이미지 (8).png ~ 이미지 (11).png)

**레이아웃:**
```
┌──────────────────────────────────────────────────────────────┐
│  메뉴 바 (파일/데이터/로봇, 생성/저장/다른이름저장, 맵선택)      │
├──┬───────────────────────────────────────────┬───────────────┤
│  │                                           │               │
│ T│          편집 캔버스                        │ Selected Item │
│ o│          (CAD 배경 + Zone + Route + Node)  │ Property      │
│ o│                                           │ Panel         │
│ l│                                           │               │
│ b│                                           │               │
│ a│                                           │               │
│ r│                                           │               │
│  │  ┌──────┐                                 │               │
│  │  │미니맵 │                                 │               │
│  │  └──────┘                                 │               │
├──┴──────────────────────┬────────────────────┴───────────────┤
│  상태 바 (좌표 표시)     │  하단 Toolbar (Undo/Redo/도구들)    │
└─────────────────────────┴────────────────────────────────────┘
```

**구성 요소:**
- **메뉴 바**: File(파일) / Data(데이터) / Robot(로봇) 탭, Create/Save/Save As 버튼, 맵 선택 드롭다운, DWG 파일명 표시, 진행률 표시
- **Left Toolbar** (아이콘 세로): 선택, 포인트, Zone 그리기, 노드, 링크, 앵커, 도구들
- **편집 캔버스**: 그리드 배경 위 CAD 도면, Route Graph (파란 선 + 노드), Zone 폴리곤 (컬러 반투명 영역), 설비 아이콘
- **Property Panel** (오른쪽):
  - Selected Item 요약 (Area 7개, Node 0, Port 0, Link 0)
  - 노드 속성 (노드 번호, X/Y 좌표, 높이, 회전, 그룹)
  - 영역 속성 (영역 관리자, 영역 타입/트랜짓, 탭: 통과 속성/이름/마커)
- **미니맵**: 좌하단 축소 미리보기
- **하단 Toolbar**: Undo/Redo, 그리기 도구, 저장, 스냅샷 등 아이콘 배열
- **한국어 UI** 확인 (이미지 (10), (11): 파일/데이터/로봇, 선택된 항목, 노드 속성, 영역 속성)

**4장의 세부 차이:**
- 이미지 (8)/(9): 영문 UI, Layout Property 편집 (레이아웃 전체 속성)
- 이미지 (10): 한국어 UI, Route Graph 편집 (노드 선택 → 노드 속성)
- 이미지 (11): 한국어 UI, Zone/Area 편집 (영역 선택 → 영역 속성, 반투명 컬러 폴리곤)

**특징:**
- **CAD 편집기 전문 레이아웃** — 맵 편집 도구와 Property Panel 조합
- Left Toolbar가 그리기 도구 모음 (Photoshop/CAD 편집기 패턴)
- Property Panel이 선택 객체에 따라 동적 변경 (Layout/Node/Area)
- 미니맵으로 전체 보기 지원
- Undo/Redo 하단 배치
- 다크 모드에서 Route Graph(파란선)와 Zone(컬러)이 명확히 구분됨

**Probe 적용:**
- 레이아웃 편집기 구조를 거의 그대로 차용
- Left Toolbar 도구 구성: ui_spec §4.2의 도구 목록과 매핑 (Select/Zone Draw/Route Node/Route Link/Anchor/Equipment/Coordinate/Measure)
- Property Panel: 선택 객체별 동적 폼 (Zone → Taxonomy/Rules, Node → 좌표/제약, Link → 방향/속도/비용)
- 미니맵 유지

---

### 1.6 종합 그리드 (관제 UI 레퍼런스 종합)

12장의 스크린샷을 A4 그리드로 배치한 종합 이미지. 라이트/다크 모드 쌍으로 배열. 전체 시스템의 화면 흐름을 한눈에 확인 가능.

---

## 2. 핵심 디자인 패턴 추출

### 2.1 공통 레이아웃 패턴

|------|-------------|-----------|
| **Left Nav (좁은 아이콘 메뉴)** | 전체 앱 내비게이션 (Solution/Reference/Software 등) | SideNav로 차용, 뷰별 서브메뉴 |
| **Master-Detail (목록 + 상세 패널)** | 기준정보 CRUD (Robot Reference) | 모든 CRUD 화면에 적용 |
| **3-Column (List + Tree + Detail)** | 솔루션 관리 | 솔루션 상세 화면 |
| **Map-Centric (맵 70%+ 비율)** | 관제 뷰, 레이아웃 편집기 | 관제 뷰, 레이아웃 편집기 |
| **Right Summary Panel** | 관제 뷰 (Order/Robot 현황) | 관제 뷰 사이드 패널 |
| **Map Popup** | 로봇 클릭 시 인라인 팝업 | 로봇 정보 팝업 + 주행 뷰 진입 |

### 2.2 시각 디자인 패턴

|------|-------------|-----------|
| **다크/라이트 모드** | 전 화면 양방향 지원 | MUI Theme Provider로 구현 |
| **색상 코딩** | 로봇 상태 (녹/적/회), Zone (파란 반투명), Route (녹색 화살표) | 유사 색상 체계 + Zone Taxonomy별 색상 추가 |
| **숫자 강조 카드** | Order 2, Robot Ready 1/Error 1 등 큰 숫자 | KPI Gauge + 상태 카드에 적용 |
| **아이콘 기반 Toolbar** | 왼쪽 세로 아이콘 메뉴 (편집기/관제) | Left Toolbar 동일 패턴 |
| **액센트 컬러** | 주황(FLEET SOLUTION 로고, 강조), 흰/검정(배경) | Probe 브랜드 컬러 정의 필요 |
| **미니맵** | 편집기 좌하단 | 편집기 + 관제 뷰에도 적용 고려 |

### 2.3 컴포넌트 패턴

|------|-------------|---------------|
| 상단 바 | 로고 + 버전 + 시간 + 아이콘 메뉴 | MUI AppBar |
| 데이터 테이블 | 체크박스 + 정렬 + 검색 + 액션 | MUI DataGrid + Tanstack Table |
| 카드 목록 | 솔루션 카드 (이름, 날짜, 상태 Chip) | MUI Card + Chip |
| 속성 폼 | 오른쪽 패널, 라벨 + 입력 | MUI TextField/Select/Autocomplete |
| 트리 구조 | 솔루션 구성 트리 | MUI TreeView |
| 탭 전환 | Order/Mission/Robot 탭 | MUI Tabs |
| 상태 Chip | Ready/Error/Running | MUI Chip (color variant) |
| 팝업 | 맵 위 로봇 정보 | MUI Popover 또는 OpenLayers Overlay (ADR-023) |

---

## 3. Probe에서 추가/개선할 영역


|------|-------------|---------------|
| **KPI 대시보드** | 관제 뷰 Right Panel에 숫자 카드만 | ECharts Gauge 3개 (Makespan/Utilization/Autonomy) + 트렌드 라인 |
| **Live Rewind** | 없음 | 시간 슬라이더 + 재생 컨트롤 (ADR-003) |
| **Replay/Benchmark** | 없음 (별도 분석 도구) | 분석 뷰 내 Replay 재생기 + Benchmark 비교 차트 |
| **주행 뷰** | 스크린샷에 없음 | 로봇 개별 상태 + 센서 시각화 + 수동 제어 + E-Stop |
| **Zone Taxonomy** | Zone 영역만 표시 | 6종 Taxonomy별 색상 코딩 + 필터 |
| **작업지시서** | 스크린샷에 없음 | Step 편집기 + Zone 바인딩 |
| **DXF 레이어 매핑** | DWG 직접 로드 (레이어 매핑 UI 불명확) | DXF 레이어 → Semantic 매핑 다이얼로그 (명시적 UI) |
| **i18n** | 한국어/영어 확인 | 한국어/영어/중국어 + 동적 전환 |
| **PWA** | 데스크톱 앱 (Blazor) | PWA (웹 기반, 설치 가능) |
| **Promotion Gate** | 없음 | 솔루션 승격 점검 체크리스트 UI |

---

## 4. 디자인 가이드라인

### 4.1 컬러 팔레트 (초안)

| 용도 | 라이트 모드 | 다크 모드 | 비고 |
|------|-----------|----------|------|
| 카드/패널 | #FFFFFF | #2D2D2D | |
| 로봇 정상 | #4CAF50 (녹색) | 동일 | |
| 로봇 에러 | #F44336 (빨간) | 동일 | |
| 로봇 충전 | #2196F3 (파란) | 동일 | |
| Zone 오버레이 | rgba(33, 150, 243, 0.2) | rgba(33, 150, 243, 0.3) | 반투명 파란 |
| Route Graph | #4CAF50 (녹색) | 동일 | 방향 화살표 포함 |

### 4.2 타이포그래피

| 용도 | 크기 | 비고 |
|------|------|------|
| 페이지 제목 | 24px / Bold | |
| 섹션 제목 | 18px / SemiBold | |
| 데이터 라벨 | 14px / Regular | |
| 데이터 값 | 14px / Medium | |
| 숫자 강조 (KPI) | 32~48px / Bold | 관제 뷰 상태 카드 |
| 맵 라벨 | 12px / Medium | Zone/설비 이름 |

### 4.3 반응 원칙

| 원칙 | 적용 |
|------|------|
| 맵 중심 | 관제 뷰에서 맵이 화면의 70% 이상 |
| 요약 먼저 | Right Panel은 숫자 카드 → 탭으로 상세 전환 |
| 인라인 편집 | Master-Detail에서 선택 → 오른쪽 패널에서 바로 편집 |
| 최소 모달 | 모달 대화상자 최소화, 패널 전환 선호 |
| 상태 즉시 반영 | WebSocket 이벤트 → 맵/패널 실시간 갱신 |

---

## 5. 레퍼런스 매핑

|-------------|-----------|----------|
| Login | Login | 거의 동일 (서버 정보 패널 포함) |
| Fleet Solution (솔루션 관리) | 솔루션 관리 뷰 | 3-Column 구조 차용, 트리 구조 변경 |
| Robot Reference | 기준정보 관리 (로봇 모델) | Master-Detail 패턴 동일, Capability 편집 추가 |
| Fleet Management (관제) | 관제 뷰 | 맵 중심 + Right Panel 차용, KPI/Live Rewind 추가 |
| Fleet Studio (편집기) | 레이아웃 편집기 | 거의 동일 구조, DXF 매핑 UI + Zone Taxonomy 추가 |
| (없음) | 주행 뷰 | 신규 설계 |
| (없음) | 분석 뷰 | 신규 설계 |
