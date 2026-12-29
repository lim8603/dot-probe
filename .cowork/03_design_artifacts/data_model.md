# Data Model

> 데이터 구조 및 저장소 설계 — 영속성 계층의 명세

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-001 ~ INT-007 |
| 저장소 유형 | PostgreSQL (RDBMS) · TimescaleDB (Time-series) · Redis (Cache/Buffer) · SQLite (Embedded RDBMS) · MCAP (로봇 블랙박스 · dot-logger · CON-004 #543) · Append-only File (Event Log SSOT) |
| 기술 스택 | PostgreSQL 16+, TimescaleDB 확장, Redis 7, SQLite 3, dot-logger (MCAP) |
| 버전 | 1.0 |
| 상태 | Draft |
| 작성일 | 2026-04-03 |

---

## 1. 저장소 개요

### 1.1 저장소 맵

```
[솔루션 관리 서버]                    [관제 서버]
  PostgreSQL 16+                     TimescaleDB (PG 16+ 확장)
  ├─ 기준정보 (CRUD)                 ├─ probe_events (hypertable)
  ├─ 솔루션 라이프사이클              ├─ robot_states (hypertable)
  ├─ 소프트웨어 / OTA                 ├─ missions, tasks, orders
  └─ audit_log                       ├─ traffic_incidents
                                     ├─ resource_leases
                                     ├─ energy_schedules
                                     ├─ run_bundles, snapshots
                                     └─ kpi_reports
                                    Redis 7
                                     ├─ Stream: probe:events:{solutionId}
                                     ├─ Hash: robot:{robotId}
                                     └─ String: wi_pack:{hash}
                                    Append-only File
                                     └─ Event Log SSOT (§6)

[로봇/시뮬레이션 서버]
  SQLite 3
  ├─ robot_config
  ├─ task_history
  └─ local_settings
  MCAP 블랙박스 (dot-logger · CON-004 #543)
  └─ control · safety · power · alarm · task · log 채널
```

### 1.2 저장소별 역할

| 저장소 | 위치 | 역할 | CON | ADR |
|--------|------|------|-----|-----|
| PostgreSQL 16+ | 솔루션 관리 서버 | 기준정보, 감사 로그 | CON-002 | — |
| TimescaleDB | 관제 서버 | Event Log 2차(인덱스), State Time-series, 운영 데이터 | CON-002, CON-006 | ADR-003 |
| Redis 7 | 관제 서버 | 이벤트 버퍼, 실시간 팬아웃, Live Rewind, 로봇 상태 캐시 | — | ADR-003 |
| SQLite 3 | 로봇/시뮬레이션 서버 | 로봇 설정, 실행 이력 | CON-003 | — |
| MCAP 블랙박스 (dot-logger) | 로봇/시뮬레이션 서버 | 제어 · 안전 · 전원 · 알람 · 작업 기록(링 · 사건 창) · 운영 로봇 최소선 · InfluxDB · 네트워크 출력은 모델 설정 | CON-004 | ADR-006 Am.3 |
| Append-only File | 관제 서버 | Event Log SSOT 원본 (fdatasync, crash-safe) | CON-005 | ADR-003 |

---

## 2. 솔루션 관리 서버 — PostgreSQL 16+

BC: Solution (INT-001)

### 2.1 `users`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 사용자 ID |
| username | VARCHAR(100) | UNIQUE, NOT NULL | 로그인 아이디 |
| password_hash | VARCHAR(255) | NOT NULL | bcrypt 해시 (CON-009) |
| role | VARCHAR(20) | NOT NULL | Developer / Administrator / Manager / Operator |
| state | VARCHAR(20) | NOT NULL, DEFAULT 'Active' | Active / Locked / Deleted |
| failed_login_count | INT | NOT NULL, DEFAULT 0 | 연속 실패 횟수 (BR-SOL-06) |
| locked_until | TIMESTAMPTZ | | 잠금 해제 시각 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_users_username | username | UNIQUE B-Tree |
| idx_users_state | state | B-Tree |

**비즈니스 규칙:** 삭제는 논리 삭제 (state → Deleted), 동일 ID 재등록 불가 (BR-SOL-05).

---

### 2.2 `layouts`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 레이아웃 ID |
| name | VARCHAR(200) | NOT NULL | 레이아웃 이름 |
| description | TEXT | | 설명 |
| cad_source_type | VARCHAR(10) | | DXF / DWG |
| cad_source_filename | VARCHAR(500) | | 원본 CAD 파일명 |
| created_by | UUID | FK → users(id) | 생성자 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| version | INT | NOT NULL, DEFAULT 1 | Optimistic Locking |

> 표기 주의(ADR-024): 실제 테이블명은 `maps`다(0019 리네임). UI 라벨 = "배경".

---

### 2.2.1 `map_versions` (0023 — ADR-028, TASK-059 §B)

배경의 **발행 단위**(`domain_model` §3.7 `MapVersion`). 원본 도면 + 레이어 시맨틱 매핑 + CRS + 파생 extent + 렌더된 타일 피라미드 + 콘텐츠 해시가 한 벌이며, **발행되면 불변**이다(ADR-020 축 5) — 재임포트·CRS 변경은 덮어쓰지 않고 v(n+1)을 발행한다.

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 배경 버전 ID |
| map_id | UUID | FK → maps(id) ON DELETE CASCADE, NOT NULL | 소속 배경(계보 헤더) |
| version_no | INT | NOT NULL | 계보 번호(`v4`). `maps.version`(낙관락)과 **다른 축** |
| content_hash | VARCHAR(64) | NOT NULL | SHA-256(원본 바이트 + 레이어 매핑 + CRS) |
| source_format | VARCHAR(10) | NOT NULL | 현재 `DXF`만 |
| source_filename | VARCHAR(500) | NOT NULL | 업로드 원본 파일명(정규화 저장) |
| source_size_bytes | BIGINT | NOT NULL | 원본 크기 |
| storage_path | VARCHAR(500) | NOT NULL | 자산 디렉터리(원본 사본 + 타일). 바이너리는 파일시스템, DB는 포인터만(ADR-028 축 B, `sw_packages` 선례) |
| layer_mapping | JSONB | NOT NULL | `[{layer, semantic, entity_count}]` · semantic ∈ structure/drawing/excluded |
| crs | JSONB | NOT NULL | `{unit_scale, origin_x, origin_y, y_axis_down}` — 이 버전에 고정 |
| extent | JSONB | NOT NULL | `{min_x, min_y, max_x, max_y}` (m). **서버 산출값**, 클라 입력 아님 |
| tile_min_zoom / tile_max_zoom | INT | NOT NULL | 실제 렌더된 레벨 범위(z0~). 깊이는 현장 규모가 정한다 |
| tile_count | INT | NOT NULL | 렌더된(비어 있지 않은) 타일 수 — 피라미드는 희소 |
| created_by | UUID | FK → users(id) | 발행자(토큰 유래) |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:**

| 이름 | 컬럼 | 유형 | 비고 |
|------|------|------|------|
| idx_map_versions_map_content | (map_id, content_hash) | Unique | 같은 배경에 같은 입력 재발행 = 409. **전역 유일이 아니다** — 서로 다른 배경이 같은 도면에서 출발할 수 있다(#107 E2E 가 적발) |
| idx_map_versions_content_hash | content_hash | Index | 해시 역조회 |
| idx_map_versions_map_no | (map_id, version_no) | Unique | 계보 번호 중복 방지 |
| idx_map_versions_map | map_id | Index | 계보 조회 |

---

### 2.2.2 `map_version_jobs` (0024 — ADR-028 §7, #108)

배경 발행의 **비동기 절반**을 담는 작업 행. 파싱·매핑 해석·해시·중복 판정은 요청 안에서 끝나므로(입력 오류 = 404/422/409 그대로), 이 행이 다루는 것은 **래스터화와 자산 기록**뿐이다.

인메모리가 아니라 DB에 두는 이유: 프로세스가 재시작하면 인메모리 진행 상태는 사라지고, 그 작업을 폴링하던 위저드는 **끝나지 않는 폴링**에 남는다. 행으로 두면 기동 시 잔여 `rendering`/`storing`을 실패로 마킹해 폴링이 닫힌다(단일 인스턴스 가정 — 수평 확장 시 작업 소유권 도입 필요).

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 작업 ID(위저드가 폴링하는 핸들) |
| map_id | UUID | FK → maps(id) ON DELETE CASCADE, NOT NULL | 대상 배경 |
| import_id | UUID | NOT NULL | 유래한 스테이징 업로드(진단용) |
| status | VARCHAR(20) | NOT NULL | `rendering` → `storing` → `completed` / `failed`. 파싱은 이미 끝났으므로 `parsing` 상태는 없다 |
| source_filename | VARCHAR(500) | NOT NULL | 표시용 |
| content_hash | VARCHAR(64) | NOT NULL | 큐잉 전 **동기로 결정**된 값 — 호출자가 완료를 기다리지 않고 자기 발행을 식별한다 |
| map_version_id | UUID | FK → map_versions(id) ON DELETE SET NULL | 완료 시 발행된 버전. SET NULL 이라 자산 회수가 작업 이력을 끌고 가지 않는다 |
| error | TEXT | | 실패 사유(위저드에 그대로 표시) |
| created_by | UUID | FK → users(id) | 발행자 |
| created_at / updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:** `idx_map_version_jobs_map`(map_id) · `idx_map_version_jobs_status`(status — 기동 시 고아 정리 스캔).

**자산 위생(D4):** 스테이징은 TTL 24h janitor 가 회수한다(발행 성공 시 즉시 삭제, 실패 시 재시도 위해 보존). 발행 버전 삭제는 자산을 함께 회수하되, **솔루션이 참조하는 배경의 최신 버전은 거부**한다 — 편집기가 계보 최신을 바닥에 깔므로 저장된 오버레이 좌표 밑에서 CRS·extent 가 바뀐다.

---

### 2.3 `world_packs`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | World Pack ID |
| layout_id | UUID | FK → layouts(id), NOT NULL | 소속 레이아웃 |
| world_pack_hash | VARCHAR(64) | UNIQUE, NOT NULL | SHA-256 해시 (재현성 키) |
| manifest | JSONB | NOT NULL | manifest.json 내용 |
| world_ir | JSONB | NOT NULL | world.ir.json 내용 |
| meta_mapping | JSONB | | meta_mapping.json 내용 |
| pack_data | BYTEA | | 직렬화된 Pack 바이너리 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_world_packs_hash | world_pack_hash | UNIQUE B-Tree |
| idx_world_packs_layout | layout_id | B-Tree |

**비즈니스 규칙:** IR 수정 시 새 hash 발급, 기존 버전 보존 (BR-SOL-07). World Pack은 불변 — 수정하지 않고 새 행을 추가.

---

### 2.4 `robot_models`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 로봇 모델 ID |
| name | VARCHAR(200) | NOT NULL | 모델명 |
| manufacturer | VARCHAR(200) | NOT NULL | 제조사 |
| capabilities | JSONB | NOT NULL, DEFAULT '[]' | HashSet\<CapabilityId\> (ADR-002) |
| capability_params | JSONB | NOT NULL, DEFAULT '{}' | HashMap\<CapabilityId, Value\> |
| turning_radius_mm | INTEGER | > 0 | 최소 회전 반경 — 조향식만 (0077 · TASK-165 S2) |
| runtime_min | INTEGER | > 0 | 만충 가동 시간(분) — 게이트 `battery_swap_enough` (0079 · TASK-165 S4) |
| charge_time_min | INTEGER | > 0 | 충전 시간(분) — 위와 한 쌍 (0079) |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

---

### 2.5 `robot_instances`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 로봇 인스턴스 ID |
| model_id | UUID | FK → robot_models(id), NOT NULL | 소속 모델 |
| serial_number | VARCHAR(100) | UNIQUE, NOT NULL | 시리얼 번호 (MQTT 토픽용) |
| capabilities_override | JSONB | | 인스턴스별 Capability 오버라이드 |
| capability_params_override | JSONB | | 인스턴스별 파라미터 오버라이드 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_robot_instances_serial | serial_number | UNIQUE B-Tree |
| idx_robot_instances_model | model_id | B-Tree |

---

### 2.6 `equipment_types` · `equipments` (ADR-062, 0039)

설비는 **종류(kind, 코드 카탈로그 `equipment_kinds.rs`) → 타입(레퍼런스, 이 표) → 개체(설치 유닛) → 배치(솔루션
오버레이, TASK-173 S2)** 네 층으로 읽는다. 종류마다 **범용 시스템 타입 행**(이름 = kind, `is_system`)이 시드되어 제조사가
미정인 설비를 먼저 등록할 수 있다. 읽기는 뷰 `equipment_type_rows`(+`instance_count`) · `equipment_rows`(+`type_name` ·
`equipment_type`=종류 · `manufacturer_id` · `type_is_system`)로 한다.

**`equipment_types`** — 레퍼런스(글로벌)

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 타입 ID |
| name | VARCHAR(200) | NOT NULL, UNIQUE | 벤더 모델명 (시스템 행 = kind 이름) |
| kind | VARCHAR(30) | NOT NULL | 종류 — Charger / SwapStation / Shutter / Door / Conveyor / Elevator / Workstation (자유 문자열 허용 = escape hatch) |
| manufacturer_id | UUID | FK organizations, RESTRICT | 제조사 = 조직의 다른 역할 (ADR-030 Amd.1 — 0033 의 개체 컬럼에서 이동) |
| spec | JSONB | NOT NULL, DEFAULT '{}' | 공유 제원 — 종류의 JSON Schema(`GET /equipment-kinds`)가 모양을 정한다. `SwapStation` = `spare_batteries`(필수 · 게이트 재료 · 개체 `properties` 가 덮어쓴다) · `swap_time_min` (TASK-165 S4) |
| is_system | BOOLEAN | NOT NULL, DEFAULT false | 시드 범용 행 — 삭제 불가·종류 변경 불가 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**`equipments`** — 개체(글로벌 · AppShell 에서만 생성)

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 설비 개체 ID |
| name | VARCHAR(200) | NOT NULL | 개체명 (현장 이름·자산번호) |
| type_id | UUID | NOT NULL, FK equipment_types, RESTRICT | 타입 — 개체가 있는 타입은 삭제 불가 |
| properties | JSONB | NOT NULL, DEFAULT '{}' | 이 한 대의 속성 (공유 제원은 타입 `spec`) |
| capabilities | JSONB | NOT NULL, DEFAULT '[]' | 선언 능력 (ADR-038 · 0027) |
| organization_id | UUID | FK organizations, RESTRICT | 소유 조직 (ADR-030 · 0026) |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

---

### 2.7 `payloads`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 운반물 타입 ID |
| name | VARCHAR(200) | NOT NULL | 운반물명 |
| weight_kg | DOUBLE PRECISION | | 무게 (kg) |
| volume_m3 | DOUBLE PRECISION | | 부피 (m³) |
| material | VARCHAR(100) | | 재질 |
| handling_notes | TEXT | | 취급 주의사항 |
| instance_tracking | BOOLEAN | NOT NULL, DEFAULT false | 인스턴스 추적 활성화 여부 |
| on_cancel | VARCHAR(20) | CHECK (`refuse_continue` · `refuse_wait` · `accept_hold`) | 이 운반물을 실은 주문을 상위가 취소할 때(ADR-035 Am.5). NULL = 정책의 `payload_hold.on_cancel` |
| on_mismatch | VARCHAR(20) | CHECK (`wait` · `put_away` · `carry_on`) | 읽은 짐이 주문의 짐이 아닐 때(ADR-115 D5). NULL = 정책의 `payload_hold.on_mismatch` |
| carry_unread | BOOLEAN | NOT NULL, DEFAULT false | ID 를 읽지 못한 짐을 확인 없이 원래 목적지로 나르는가(ADR-115 D6) |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

---

### 2.8 `payload_instances`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 인스턴스 ID |
| payload_id | UUID | FK → payloads(id), NOT NULL | 소속 운반물 타입 |
| serial_number | VARCHAR(100) | UNIQUE, NOT NULL | 시리얼 번호 |
| state | VARCHAR(20) | NOT NULL, DEFAULT 'Active' | Active / Retired / Lost |
| usage_count | INT | NOT NULL, DEFAULT 0 | 사용 횟수. 한 번 = 로봇이 그 짐을 날라 내려놓은 것이 확인된 때 |
| max_usage | INT | | 최대 사용 횟수 (NULL = 무제한) |
| max_usage_reached | BOOLEAN | 계산 칸 | `usage_count >= max_usage`. 알리기만 하고 운반을 막지 않는다 |
| place_kind | TEXT | NOT NULL, DEFAULT 'unknown', CHECK | 자리의 종류: `port` · `node` · `robot` · `unknown` |
| place_id | TEXT | | 포트 · 노드 · 로봇 개체의 id. `unknown` 이면 사람이 적은 말(현장에 없는 자리)이거나 NULL |
| place_solution_id | UUID | | 그 자리가 속한 솔루션 |
| last_known_zone_id | VARCHAR(100) | | 옛 구역 이름. 읽기만 하고 아무도 쓰지 않는다 |
| last_robot_id | UUID | | 마지막으로 나른 로봇 |
| last_tracked_at | TIMESTAMPTZ | | 그 자리에 있게 된 때 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_payload_instances_serial | serial_number | UNIQUE B-Tree |
| idx_payload_instances_payload | payload_id | B-Tree |
| idx_payload_instances_zone | last_known_zone_id | B-Tree (WHERE last_known_zone_id IS NOT NULL) |

**비즈니스 규칙:**
- `instance_tracking = true`인 운반물 타입에만 인스턴스 생성 가능
- 자리(`place_*` · `last_robot_id` · `last_tracked_at`)와 `usage_count` 는 관제가 쌓은 줄(`payload_moves`)을 Solution 이 1 분마다 읽어 고친다([ADR-115](adrs/ADR-115.md) D10). 자리는 `last_tracked_at` 보다 새로운 줄만 덮고, 횟수는 줄이 온 순서와 관계없이 더한다. 이때 `updated_at` 은 바뀌지 않는다(사람의 수정과 겹치지 않는다)
- `PUT /payload-instances/{id}` 는 등록 정보만 고친다. 본문에 온 횟수 · 자리는 받되 저장하지 않는다. `POST` 는 지금까지의 `usage_count` 만 받는다
- 사람이 손으로 옮겼거나 횟수가 틀렸으면 `PUT /payload-instances/{id}/tracking` 으로 바로잡는다. 누가 무엇을 무엇으로 고쳤는지 `audit_log`(`payload_instance.tracking`)에 남는다. 바로잡은 자리는 그보다 오래된 줄이 덮지 못한다. 사람이 읽은 뒤 줄이 그 값을 바꿨으면 409 로 거절한다(읽었던 횟수 · `last_tracked_at` 을 함께 보낸다)
- 때가 지금(Solution DB 의 시계)보다 뒤인 줄은 지금으로 잘라 자리에 적는다. 저장된 `last_tracked_at` 이 지금보다 뒤면 새 줄이 이긴다. 줄의 이력(`payload_moves.at`)에는 관제가 말한 때를 그대로 남긴다

**`payload_moves`** — 관제에서 받은 줄. 관제가 다시 시작하면 같은 줄이 또 올 수 있어, 받은 `id` 를 남기고 처음 한 번만 반영한다. 반영과 기록은 한 트랜잭션이다. 지우지 않는다(짐의 이력).

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 줄의 id. 관제가 스텝 · 무슨 일에서 만들어 다시 말해도 같다 |
| serial_number | TEXT | NOT NULL | 읽거나 사람이 넣은 개체 id. `payload_instances.serial_number` 로 찾는다 |
| payload_type | TEXT | | 주문의 운반물 종류. 개체의 등록과 다를 수 있다 |
| kind | TEXT | NOT NULL | `loaded`(실림) · `put_down`(놓음) · `settled`(사람이 정리함) · `missing`(적힌 포트에 없음 · 자리 = 없었던 그 포트 · 개체의 자리가 그 포트일 때만 「모름」으로 바꿈) |
| place_kind · place_id | TEXT | place_kind NOT NULL | 자리. 위와 같다 |
| solution_id | UUID | NOT NULL | 관제가 그때 맡고 있던 솔루션 |
| robot_id · order_id | UUID | | 나른 로봇 · 주문 |
| at | TIMESTAMPTZ | NOT NULL | 관제가 안 때(관제의 벽시계) |
| counts | BOOLEAN | NOT NULL | 1 회로 세는지. `put_down` 만 참이고, 한 번 놓은 것을 다시 하면 거짓 |
| payload_instance_id | UUID | | 반영한 개체. NULL = 등록되지 않은 id 라 기록만 남음 |
| taken_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | 받은 때 |

---

### 2.9 `work_instruction_packs`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Pack ID |
| name | VARCHAR(200) | NOT NULL | 지시서명 |
| pack_hash | VARCHAR(64) | UNIQUE, NOT NULL | SHA-256 무결성 해시 |
| approval_state | VARCHAR(20) | NOT NULL, DEFAULT 'Draft' | Draft / Review / Approved |
| zone_binding | JSONB | | Zone ID + Pack 버전 매핑 |
| pack_data | BYTEA | | Pack 바이너리 |
| approved_by | UUID | FK → users(id) | 승인자 |
| approved_at | TIMESTAMPTZ | | 승인 시각 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**비즈니스 규칙:** Approved 상태만 솔루션에서 사용 가능. 승인 시 이전 버전 자동 비활성 (BR-SOL-08). 해시 불일치 시 절대 실행하지 않음 (BR-ROB-06).

---

### 2.10 `instruction_steps`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Step ID |
| pack_id | UUID | FK → work_instruction_packs(id), NOT NULL | 소속 Pack |
| sequence | INT | NOT NULL | 순서 (0-based) |
| step_type | VARCHAR(30) | NOT NULL | Move / Recognize / Manipulate / Confirm |
| parameters | JSONB | NOT NULL | Step별 파라미터 |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_instruction_steps_pack_seq | (pack_id, sequence) | UNIQUE B-Tree |

---

### 2.11 `sw_packages`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 패키지 ID |
| name | VARCHAR(200) | NOT NULL | 패키지명 |
| version | VARCHAR(50) | NOT NULL | SemVer |
| target_device_type | VARCHAR(100) | NOT NULL | 대상 장치 타입 |
| package_hash | VARCHAR(64) | UNIQUE, NOT NULL | SHA-256 무결성 해시 |
| signature | VARCHAR(128) | NOT NULL | Ed25519 서명 (CON-010) |
| file_size_bytes | BIGINT | | 파일 크기 |
| storage_path | VARCHAR(500) | NOT NULL | 파일 저장 경로 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**비즈니스 규칙:** 서명 검증 실패 시 배포 즉시 거부 — 예외 없음 (BR-SOL-04).

---

### 2.12 `solutions`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | 솔루션 ID |
| name | VARCHAR(200) | NOT NULL | 솔루션명 |
| layout_id | UUID | FK → layouts(id), NOT NULL | 레이아웃 |
| world_pack_hash | VARCHAR(64) | NOT NULL | 사용 중인 World Pack 해시 |
| robot_assignments | JSONB | NOT NULL | 로봇 구성 (모델 ID, 수량, 인스턴스 ID 배열) |
| policy_json | JSONB | | 관제 정책 (Plugin 선택, 파라미터) |
| sw_package_ids | JSONB | | **선언** — 이 솔루션이 딛고 서는 소프트웨어 **계열** id 배열 (B47 · 0074). 0012 에 만들어질 때는 `sw_packages` 가 버전을 든 표라 이것이 곧 버전 핀이었고, 0031 의 3층 분리가 그 표를 `sw_releases` 로 개명해 나가면서 계열 포인터가 됐다 |
| sw_release_pins | JSONB | NOT NULL, DEFAULT '[]' | **핀** — 승격이 얼린 `[{ package_id, release_id, version }]` (0074). 각 선언 계열의 **그 순간 최신 판**이고 「최신」의 뜻은 계열 행의 `latest_version` 과 같다(`created_at DESC, version DESC`). ADR-020 §4 가 매니페스트에 요구하는 「SW 패키지 **버전들**」이 여기 산다 — 핀된 판은 회수되지 않는다(409) |
| payload_ids | JSONB | NOT NULL, DEFAULT '[]' | **선언** — 이 솔루션이 나르는 운반물 타입 id 배열 (TASK-165 S3 · 0078). 버전이 없어 핀이 없고, 게이트가 `payload_handling_covered` 와 적재 봉투를 이것으로 판정한다. `payload_rows.solution_count` 가 선언된 타입의 삭제를 409 로 막는다 |
| state | VARCHAR(30) | NOT NULL, DEFAULT 'Created' | 실행 축: Created / Running(Simulation) / Running(Live) / Stopped / Error |
| lifecycle | VARCHAR(10) | NOT NULL, DEFAULT 'draft' | 승격 축 (ADR-020, #092 0015): draft / live / retired — 실행 축과 직교 |
| environment_profile | VARCHAR(20) | NOT NULL, DEFAULT 'SIMULATION' | SIMULATION / SHADOW / CANARY / LIVE |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| version | INT | NOT NULL, DEFAULT 1 | Optimistic Locking |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| uniq_solutions_live_per_layout | layout_id WHERE lifecycle = 'live' | Partial Unique — 배경당 단일 라이브 (ADR-022) |

**비즈니스 규칙:**
- Running 상태에서 삭제 불가 (BR-SOL-01)
- Environment Profile 전환은 Stopped 상태에서만 (BR-SOL-02)
- **live/retired 정의는 불변** — 수정은 복사(clone) 후 (ADR-020). 예외 = `robot_assignments`(운영 매핑, draft·live 쓰기 가능)
- **live 삭제 불가**(다른 솔루션 승격으로 스위칭 후) · retired 는 start 불가(재승격 = 롤백)
- 승격(`POST /solutions/{id}/promote`) = 게이트 5체크 서버 평가 + 기존 라이브 retire + 본건 live 를 **단일 트랜잭션**으로. Administrator 전용 (#092)

---

### 2.13 `promotion_gates`

> **ADR-075 (#209, 0075)** — 기록은 bool 다섯 칸이 아니라 **검사 목록**이다. 항목 · 그룹 · 심각도의 정본 = ADR-075 §검사 카탈로그(서버 `gate_catalog::CATALOG`).

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Gate ID |
| solution_id | UUID | FK → solutions(id), NOT NULL | 대상 솔루션 |
| checks | JSONB | NOT NULL, DEFAULT '[]' | `[{ key, group, severity, status, detail, waiver_reason }]` — `status` = `passed` · `failed` · `skipped`(엔진/재료 없음 · `detail` 이 사유) · `waived`(솔루션의 예외 · `waiver_reason`). `group` = `composition` · `route_graph` · `geometry` · `ports_instructions` · `simulation`. `severity` = `blocking` · `advisory`. 카탈로그 순서로 저장 |
| force_approved | BOOLEAN | NOT NULL, DEFAULT false | 강제 승인 여부 (전체 예외) |
| force_reason | TEXT | | 강제 승인 사유 (BR-SOL-03) |
| approved_by | UUID | FK → users(id) | 승인자 (토큰에서 · 본문 무시) |
| approved_at | TIMESTAMPTZ | | 통과 시각 — 통과 규칙 = `force_approved` 이거나 차단(`blocking`) 항목에 `failed` 없음 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

〔은퇴 · 0075〕 `replay_passed` · `benchmark_passed` · `contract_test_passed` · `compatibility_passed` · `layout_integrity_passed` · `layout_integrity_detail` — 옛 행은 목록으로 이관(시뮬 셋은 `skipped`, 기록 당시 검사 없음). 솔루션 쪽 `solutions.gate_waivers` JSONB `[{ key, reason, waived_by, waived_at }]` 가 항목 단위 예외를 든다(복사 시 복제하지 않음).

---

### 2.14 `audit_log`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | BIGSERIAL | PK | 자동 증가 ID |
| user_id | UUID | FK → users(id) | 행위자 |
| action | VARCHAR(50) | NOT NULL | CREATE / UPDATE / DELETE / LOGIN / APPROVE / DEPLOY / FORCE_APPROVE. **현행 기록(#092)**: `solution.start/stop/promote/retire/clone` — 솔루션 라이프사이클 전이가 기록하며 `GET /solutions/{id}/history` 가 소비 |
| target_type | VARCHAR(50) | NOT NULL | 대상 엔티티 타입 |
| target_id | UUID | | 대상 엔티티 ID |
| detail | JSONB | | 변경 전후 값, 추가 정보 |
| ip_address | VARCHAR(45) | | 요청 IP |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_audit_log_user | user_id | B-Tree |
| idx_audit_log_target | (target_type, target_id) | B-Tree |
| idx_audit_log_created | created_at | B-Tree |

---

### 2.15 솔루션 서버 ERD

```
users ─────────────────────────────────────────┐
  │                                            │
  │ FK (created_by)                            │ FK (approved_by)
  ▼                                            ▼
layouts ──→ world_packs                   promotion_gates
              │                                ▲
              │ FK (world_pack_hash)            │ FK (solution_id)
              ▼                                │
          solutions ──────────────────────────┘
              │
              │ FK (layout_id)
              ▼
          robot_models ──→ robot_instances

equipments
payloads ──→ payload_instances
work_instruction_packs ──→ instruction_steps
sw_packages
audit_log ──→ users (FK)
```

---

## 3. 관제 서버 — TimescaleDB (PostgreSQL 16+ 확장)

BC: Fleet (INT-002, INT-004) + Event 2차 저장

관제 서버 DB는 솔루션 관리 서버 DB와 **별도 인스턴스**이다. 기준정보는 솔루션 서버에서 gRPC로 수신하며, 관제 서버는 운영 데이터만 관리한다.

### 3.1 `probe_events` (TimescaleDB Hypertable)

Event Log 2차 저장소. 인덱스 검색·시간 범위 질의·KPI 집계 용도. SSOT는 Append-only 파일 (§6).

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| event_id | UUID | NOT NULL | 이벤트 고유 ID |
| sim_time_ms | BIGINT | NOT NULL | 시뮬레이션 시간 (밀리초) |
| wall_time | TIMESTAMPTZ | NOT NULL | 실제 시간 (로깅/파티셔닝 전용) |
| event_type | VARCHAR(50) | NOT NULL | ProbeEvent 타입 (SimulationStarted, TaskCompleted 등) |
| solution_id | UUID | NOT NULL | 솔루션 ID |
| world_pack_hash | VARCHAR(64) | NOT NULL | World Pack 해시 |
| robot_id | UUID | | 관련 로봇 ID (없을 수 있음) |
| mission_id | UUID | | 관련 Mission ID |
| task_id | UUID | | 관련 Task ID |
| correlation_id | UUID | | 요청-응답 추적 |
| producer | VARCHAR(100) | NOT NULL | 발신자 (core / plugin:* / adapter:*) |
| payload | JSONB | NOT NULL | 이벤트 상세 데이터 |

**Hypertable 설정:**

```sql
SELECT create_hypertable('probe_events', 'wall_time',
  chunk_time_interval => INTERVAL '1 day');
```

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_events_solution_time | (solution_id, wall_time DESC) | B-Tree |
| idx_events_type | event_type | B-Tree |
| idx_events_robot | robot_id | B-Tree (WHERE robot_id IS NOT NULL) |
| idx_events_mission | mission_id | B-Tree (WHERE mission_id IS NOT NULL) |
| idx_events_sim_time | (solution_id, sim_time_ms) | B-Tree |
| uq_events_id_time | (event_id, wall_time) | UNIQUE B-Tree (중복 방지) |

**압축 정책:**

```sql
ALTER TABLE probe_events SET (
  timescaledb.compress,
  timescaledb.compress_segmentby = 'solution_id',
  timescaledb.compress_orderby = 'wall_time DESC'
);

SELECT add_compression_policy('probe_events', INTERVAL '7 days');
```

**Retention 정책:**

```sql
SELECT add_retention_policy('probe_events', INTERVAL '90 days');
```

> 90일 이전 데이터는 TimescaleDB에서 자동 삭제. 장기 보관은 Append-only 파일의 zstd 압축 아카이브에서 담당.

---

### 3.2 `robot_states` (TimescaleDB Hypertable)

로봇 상태 Time-series. 기본 1Hz, 이벤트 전후 10Hz (FLT-ANA-006).

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| wall_time | TIMESTAMPTZ | NOT NULL | 기록 시각 |
| sim_time_ms | BIGINT | NOT NULL | 시뮬레이션 시간 |
| solution_id | UUID | NOT NULL | 솔루션 ID |
| robot_id | UUID | NOT NULL | 로봇 ID |
| x | DOUBLE PRECISION | NOT NULL | 위치 X (m) |
| y | DOUBLE PRECISION | NOT NULL | 위치 Y (m) |
| theta | DOUBLE PRECISION | NOT NULL | 방향 (rad) |
| vx | DOUBLE PRECISION | | 선속도 X (m/s) |
| vy | DOUBLE PRECISION | | 선속도 Y (m/s) |
| omega | DOUBLE PRECISION | | 각속도 (rad/s) |
| battery_soc | DOUBLE PRECISION | | 배터리 잔량 (0.0~100.0) |
| operating_mode | VARCHAR(20) | NOT NULL | AUTOMATIC / MANUAL / SERVICE |
| driving | BOOLEAN | NOT NULL | 주행 중 여부 |
| internal_state | VARCHAR(30) | NOT NULL | Idle / Navigating / Working / Avoiding / ManualControl / EmergencyStop / Fault |
| current_task_id | UUID | | 현재 수행 중 Task ID |
| error_count | INT | NOT NULL, DEFAULT 0 | 활성 에러 수 |

**Hypertable 설정:**

```sql
SELECT create_hypertable('robot_states', 'wall_time',
  chunk_time_interval => INTERVAL '1 day');
```

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_robot_states_robot_time | (robot_id, wall_time DESC) | B-Tree |
| idx_robot_states_solution | (solution_id, wall_time DESC) | B-Tree |

**압축 정책:**

```sql
ALTER TABLE robot_states SET (
  timescaledb.compress,
  timescaledb.compress_segmentby = 'robot_id',
  timescaledb.compress_orderby = 'wall_time DESC'
);

SELECT add_compression_policy('robot_states', INTERVAL '7 days');
SELECT add_retention_policy('robot_states', INTERVAL '90 days');
```

---

### 3.3 `missions`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Mission ID |
| solution_id | UUID | NOT NULL | 솔루션 ID |
| mission_spec | JSONB | NOT NULL | Mission JSON 원본 (로봇 ID/경로/알고리즘 미포함) |
| state | VARCHAR(20) | NOT NULL, DEFAULT 'Created' | Created / Running / Completed / Failed |
| started_at_sim | BIGINT | | 시작 sim_time (ms) |
| completed_at_sim | BIGINT | | 완료 sim_time (ms) |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

---

### 3.4 `tasks`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Task ID (Probe 발급) |
| mission_id | UUID | FK → missions(id), NOT NULL | 소속 Mission |
| task_type | VARCHAR(50) | NOT NULL | Task 유형 |
| state | VARCHAR(20) | NOT NULL, DEFAULT 'Pending' | Pending / Assigned / Dispatched / InProgress / Completed / Failed / Cancelled |
| assigned_robot_id | UUID | | 할당된 로봇 ID |
| target | JSONB | NOT NULL | 목적지, 대상 등 |
| constraints | JSONB | | 제약 조건 |
| parameters | JSONB | | Task 파라미터 |
| dag_dependencies | JSONB | | Task DAG 의존성 (선행 Task ID 배열) |
| started_at_sim | BIGINT | | 시작 sim_time (ms) |
| completed_at_sim | BIGINT | | 완료 sim_time (ms) |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_tasks_mission | mission_id | B-Tree |
| idx_tasks_robot | assigned_robot_id | B-Tree (WHERE assigned_robot_id IS NOT NULL) |
| idx_tasks_state | state | B-Tree |

---

### 3.5 `order_tracking`

외부 시스템(MES/WMS/HostSim)에서 수신한 Order의 추적 레코드. Order의 소유자는 외부 시스템이며, 관제 서버는 수신·변환·결과 추적만 담당한다.

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Probe 내부 추적 ID |
| external_order_id | VARCHAR(200) | NOT NULL | 외부 시스템이 부여한 Order ID |
| order_source | VARCHAR(20) | NOT NULL | MES / WMS / ORDER_SIM |
| solution_id | UUID | NOT NULL | 솔루션 ID |
| state | VARCHAR(30) | NOT NULL, DEFAULT 'Received' | Received / Processing / Completed / PartiallyCompleted / Failed |
| linked_mission_ids | JSONB | | 변환된 Mission ID 배열 (1 Order → N Mission) |
| received_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | 수신 시각 |
| completed_at | TIMESTAMPTZ | | 완료 시각 |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_order_tracking_external | (order_source, external_order_id) | B-Tree |
| idx_order_tracking_solution | solution_id | B-Tree |
| idx_order_tracking_state | state | B-Tree |

---

### 3.6 `traffic_incidents`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Incident ID |
| solution_id | UUID | NOT NULL | 솔루션 ID |
| incident_type | VARCHAR(20) | NOT NULL | Deadlock / Congestion / ZoneBlockage |
| state | VARCHAR(20) | NOT NULL, DEFAULT 'Detected' | Detected / Resolving / Resolved |
| involved_robots | JSONB | NOT NULL | 관련 로봇 배열 [{robot_id, position, task_id}] |
| involved_zones | JSONB | | 관련 Zone ID 배열 |
| resolution | VARCHAR(30) | | Yielded / Rerouted / Reassigned / ManualIntervention |
| detected_at_sim | BIGINT | NOT NULL | 탐지 sim_time (ms) |
| resolved_at_sim | BIGINT | | 해소 sim_time (ms) |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

---

### 3.7 `resource_leases`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Lease ID |
| solution_id | UUID | NOT NULL | 솔루션 ID |
| resource_id | VARCHAR(100) | NOT NULL | 대상 자원 (Equipment ID 또는 Zone ID) |
| resource_type | VARCHAR(30) | NOT NULL | Charger / Elevator / NarrowPassage / DockingPoint |
| leaseholder_robot_id | UUID | NOT NULL | 점유 로봇 ID |
| state | VARCHAR(20) | NOT NULL, DEFAULT 'Reserved' | Reserved / Active / Released / Expired |
| timeout_ms | BIGINT | NOT NULL | Lease 만료 기간 (ms) |
| acquired_at_sim | BIGINT | NOT NULL | 예약 sim_time (ms) |
| expires_at_sim | BIGINT | NOT NULL | 만료 sim_time (ms) |
| released_at_sim | BIGINT | | 해제 sim_time (ms) |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_leases_resource_state | (resource_id, state) | B-Tree |
| idx_leases_robot | leaseholder_robot_id | B-Tree |
| uq_leases_resource_active | resource_id | UNIQUE (WHERE state = 'Active') — 상호 배제 DB 강제 |

**비즈니스 규칙:** 동일 자원에 동시 Active lease 최대 1개 — partial unique index로 DB 레벨 강제. Timeout 만료 시 자동 Released + 경고 (BR-FLT-08).

---

### 3.8 `energy_schedules`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Schedule ID |
| solution_id | UUID | NOT NULL | 솔루션 ID |
| robot_id | UUID | NOT NULL | 대상 로봇 |
| station_id | UUID | NOT NULL | 배정된 스테이션 (Equipment ID) |
| replenishment_type | VARCHAR(20) | NOT NULL | Charge / BatterySwap |
| trigger_type | VARCHAR(20) | NOT NULL | Scheduled / AutoSOC / Opportunistic |
| state | VARCHAR(30) | NOT NULL, DEFAULT 'Planned' | Planned / MovingToStation / Replenishing / Completed / Cancelled |
| trigger_soc | DOUBLE PRECISION | | 트리거 SOC (%) |
| target_soc | DOUBLE PRECISION | | 목표 SOC (%) |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |
| updated_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

---

### 3.9 `run_bundles`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Run Bundle ID |
| solution_id | UUID | NOT NULL | 솔루션 ID |
| seed | BIGINT | NOT NULL | 결정론적 RNG 시드 |
| world_pack_hash | VARCHAR(64) | NOT NULL | World Pack 해시 |
| mission_spec | JSONB | NOT NULL | Mission JSON |
| plugin_set | JSONB | NOT NULL | Plugin 조합 |
| instruction_pack_set | JSONB | | Work Instruction Pack 해시 집합 |
| determinism_level | INT | NOT NULL | 0 / 1 / 2 |
| fidelity_level | INT | NOT NULL | 0 (Low) / 1 (Medium) / 2 (High) |
| external_inputs | JSONB | | External Events (Level 1) |
| event_log_path | VARCHAR(500) | NOT NULL | Event Log 파일 경로 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**비즈니스 규칙:** 동일 DeterminismInputSet → 동일 Event Log + 동일 KPI. 항상 (Level 0 기준).

---

### 3.10 `kpi_reports`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | KPI Report ID |
| run_bundle_id | UUID | FK → run_bundles(id), NOT NULL | 소속 Run Bundle |
| makespan_seconds | DOUBLE PRECISION | NOT NULL | 소요 시간 (초) |
| utilization_percent | DOUBLE PRECISION | NOT NULL | 활용률 (%) |
| autonomy_percent | DOUBLE PRECISION | NOT NULL | 자율 완료도 (%) |
| detail | JSONB | | 로봇별 상세 KPI |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

---

### 3.11 `snapshots`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | UUID | PK | Snapshot ID |
| run_bundle_id | UUID | FK → run_bundles(id) | 소속 Run Bundle |
| solution_id | UUID | NOT NULL | 솔루션 ID |
| sim_time_ms | BIGINT | NOT NULL | 스냅샷 시점 sim_time |
| world_state | JSONB | NOT NULL | World Operational Layer 전체 상태 |
| robot_states | JSONB | NOT NULL | 모든 로봇 상태 |
| mission_states | JSONB | | 활성 Mission/Task 상태 |
| created_at | TIMESTAMPTZ | NOT NULL, DEFAULT now() | |

**인덱스:**

| 이름 | 컬럼 | 유형 |
|------|------|------|
| idx_snapshots_solution_sim | (solution_id, sim_time_ms) | B-Tree |

---

### 3.12 Continuous Aggregation (KPI 실시간 집계)

```sql
-- 분 단위 KPI 집계 뷰
CREATE MATERIALIZED VIEW kpi_per_minute
WITH (timescaledb.continuous) AS
SELECT
  time_bucket('1 minute', wall_time) AS bucket,
  solution_id,
  COUNT(*) FILTER (WHERE event_type = 'TaskCompleted') AS tasks_completed,
  COUNT(*) FILTER (WHERE event_type = 'TaskFailed') AS tasks_failed,
  COUNT(*) FILTER (WHERE event_type = 'MissionCompleted') AS missions_completed,
  COUNT(*) FILTER (WHERE event_type = 'TrafficIncidentDetected') AS incidents
FROM probe_events
GROUP BY bucket, solution_id;

SELECT add_continuous_aggregate_policy('kpi_per_minute',
  start_offset => INTERVAL '10 minutes',
  end_offset => INTERVAL '1 minute',
  schedule_interval => INTERVAL '1 minute');
```

---

### 3.13 관제 서버 ERD

```
probe_events (hypertable)     robot_states (hypertable)
      │                             │
      │ solution_id                 │ solution_id, robot_id
      ▼                             ▼
  missions ──→ tasks              order_tracking
      │           │
      │           │ assigned_robot_id
      ▼           ▼
  run_bundles ──→ kpi_reports
      │
      └──→ snapshots

  traffic_incidents     resource_leases     energy_schedules
  (solution_id)         (solution_id)       (solution_id)
```

---

## 4. 관제 서버 — Redis 7

ADR-003에 따른 이벤트 파이프라인 버퍼 + 실시간 캐시.

### 4.1 Redis Stream — 이벤트 버퍼

**키:** `probe:events:{solutionId}`

```
XADD probe:events:{solutionId} MAXLEN ~ 100000 * \
  event_id {uuid} \
  event_type {type} \
  sim_time_ms {ms} \
  robot_id {uuid} \
  payload {json}
```

| 항목 | 값 |
|------|-----|
| MAXLEN | ~ 100,000 엔트리 (약 10분 분량, 초당 10,000 이벤트 기준. 운영 환경에 따라 조정) |
| 트리밍 | 근사 트리밍 (`~`) — 성능 우선 |
| Consumer Group | `tsdb-writer` — 마이크로배치로 TimescaleDB INSERT |
| Stream ID | Redis 자동 생성 (타임스탬프 기반, `{ms}-{seq}`) |

**Live Rewind 조회:**

```
XRANGE probe:events:{solutionId} {startTimestamp} {endTimestamp} COUNT 10000
```

**실시간 구독:**

```
XREAD COUNT 100 BLOCK 0 STREAMS probe:events:{solutionId} $
```

**마이크로배치 Consumer (tsdb-writer):**

```
XREADGROUP GROUP tsdb-writer worker-1 COUNT 500 BLOCK 1000 \
  STREAMS probe:events:{solutionId} >
```

→ 500건 수집 → `COPY ... FROM STDIN` 또는 배치 INSERT → `XACK`

---

### 4.2 Redis Hash — 로봇 최신 상태

**키:** `robot:{robotId}`

```
HSET robot:{robotId} \
  x 12.345 \
  y 67.890 \
  theta 1.57 \
  vx 0.5 \
  vy 0.0 \
  omega 0.0 \
  battery_soc 85.2 \
  operating_mode AUTOMATIC \
  driving true \
  internal_state Navigating \
  current_task_id {uuid} \
  sim_time_ms 1234567890 \
  updated_at 2026-04-03T10:30:00Z
```

| 항목 | 값 |
|------|-----|
| 갱신 빈도 | 매 RobotStateUpdated 이벤트 수신 시 (1~10Hz) |
| 용도 | WebSocket `fleet.robots.positions` 팬아웃 소스, REST `/fleet/robots` 응답 |
| 만료 | 설정하지 않음 (솔루션 종료 시 DEL) |

**전체 로봇 위치 배치 조회:**

```
-- 로봇 ID 목록을 알고 있을 때
HGETALL robot:{robotId1}
HGETALL robot:{robotId2}
...
-- 또는 Pipeline으로 일괄 조회
```

---

### 4.3 Redis String — WI Pack 캐시

**키:** `wi_pack:{packHash}`

```
SET wi_pack:{packHash} {packBinaryData} EX 2592000
```

| 항목 | 값 |
|------|-----|
| 값 | Pack 바이너리 데이터 |
| TTL | 30일 (2,592,000초) — 미사용 시 퇴출 |
| 용도 | 로봇의 HTTP GET 요청 시 캐시 HIT 응답 |
| 캐시 미스 | Solution 서버에 gRPC FetchWorkInstructionPack → 수신 → SET → 응답 |

---

### 4.4 Redis 메모리 예산

| 항목 | 추정 크기 | 비고 |
|------|----------|------|
| Stream (되감기 꼬리 · 기본 보관 10분 = 세그먼트 300 s × 2) | **로봇당 ≈ 0.55 MB/분** — 50 대 ≈ 27 MB/분(10 분 ≈ 270 MB) · 300 대 ≈ 165 MB/분(10 분 ≈ 1.65 GB) | 프레임(초당 5)마다 로봇 · 살아 있는 주문 · 임무 · 알람을 통째로 싣는다 → 로봇 수에 비례. 실측 = 50 대 드릴 한 판 ≈ 35 분에 892 MB(#403 ⑱-39) · 견적식 = `deploy/docker-compose.yml` redis 주석 |
| Robot Hash (300대) | ~3MB | 300 × ~10KB |
| WI Pack 캐시 | ~100MB | Pack 크기 의존, LRU 퇴출 |
| 합계 | 스트림이 지배 | 기본 `REDIS_MAXMEMORY` 1 GB = 10 분 보관으로 ≈ 120 대까지(여유 40 %). 그보다 큰 현장 · `REWIND_STREAM_RETENTION_SECS` 를 늘린 드릴은 함께 키운다(`noeviction` — 차면 새 기록을 거부하고 관제가 `fleet_rewind_tail_stalled` 알람을 세운다 · #404). 드릴 스택(`run-local-stack.ps1`)은 시작 전에 대조해 모자라면 거부한다 |

---

## 5. 로봇/시뮬레이션 서버

### 5.1 SQLite 3 — 로봇 설정/이력

BC: Robot (INT-003). 로봇 한 대(또는 시뮬레이션 가상 로봇)마다 독립 SQLite 파일.

#### `robot_config`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| key | TEXT | PK | 설정 키 |
| value | TEXT | NOT NULL | 설정 값 (JSON 문자열) |
| updated_at | TEXT | NOT NULL | ISO 8601 |

**저장 예시:**

| key | value |
|-----|-------|
| `robot_id` | `"550e8400-e29b-41d4-a716-446655440000"` |
| `serial_number` | `"SR-2024-001"` |
| `fleet_broker_url` | `"mqtt://192.168.1.100:1883"` |
| `fleet_id` | `"fleet-a"` |
| `localization_strategy` | `"ReflectorSLAMFusion"` |
| `kinematics_model` | `"Differential"` |
| `capabilities` | `["NAVIGATION","DOCKING","PERCEPTION"]` |

#### `task_history`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| id | TEXT | PK | Task ID (UUID) |
| task_type | TEXT | NOT NULL | Task 유형 |
| state | TEXT | NOT NULL | 최종 상태 |
| assigned_at | TEXT | | 할당 시각 (ISO 8601) |
| completed_at | TEXT | | 완료 시각 |
| result | TEXT | | 결과 요약 (JSON) |

#### `local_settings`

| 필드 | 타입 | 제약 | 설명 |
|------|------|------|------|
| key | TEXT | PK | 설정 키 |
| value | TEXT | NOT NULL | 설정 값 |
| description | TEXT | | 설명 |

---

### 5.2 InfluxDB 2.x OSS — 센서 Time-series

> **#543 CON-004 개정 — 이 절은 Probe 가 만드는 저장소가 아니다(옛 설계 기록).** 로봇 기록 = dot-logger MCAP 블랙박스(채널 = `design_notes/TASK-259_dot_logger_import.md` §2). InfluxDB 출력을 켜는 로봇의 측정 모양은 dot-logger 의 InfluxDB 출력이 정하고, 그 자원은 로봇을 만드는 쪽의 책임이다. ADR-006 Am.3.

BC: Robot — TelemetryService (INT-003). 7일 보존 (CON-004).

**Bucket:** `robot_telemetry`
**Retention:** 7일

#### Measurement: `robot_sensors`

| 태그 | 설명 |
|------|------|
| robot_id | 로봇 UUID |
| sensor_type | lidar / imu / encoder / camera / safety_scanner |

| 필드 | 타입 | 설명 |
|------|------|------|
| x | Float | 위치 X (m) |
| y | Float | 위치 Y (m) |
| theta | Float | 방향 (rad) |
| linear_velocity | Float | 선속도 (m/s) |
| angular_velocity | Float | 각속도 (rad/s) |
| battery_soc | Float | 배터리 잔량 (%) |
| battery_voltage | Float | 배터리 전압 (V) |
| cpu_usage | Float | CPU 사용률 (%) |
| memory_usage | Float | 메모리 사용률 (%) |
| scan_data | String | LiDAR 스캔 데이터 (압축 바이너리, 선택) |

**쓰기 예시 (Line Protocol):**

```
robot_sensors,robot_id=550e8400...,sensor_type=imu x=12.345,y=67.890,theta=1.57,linear_velocity=0.5,angular_velocity=0.02,battery_soc=85.2 1712345678000000000
```

**쿼리 예시 (Flux):**

```flux
from(bucket: "robot_telemetry")
  |> range(start: -1h)
  |> filter(fn: (r) => r._measurement == "robot_sensors")
  |> filter(fn: (r) => r.robot_id == "550e8400...")
  |> filter(fn: (r) => r._field == "battery_soc")
```

---

## 6. Event Log 파일 — Append-only SSOT

### 6.1 파일 구조

```
data/
  event_logs/
    {solutionId}/
      {YYYY-MM-DD}/
        events_{HH}.log          ← 시간별 분할
        events_{HH}.log.idx      ← sim_time → 파일 오프셋 인덱스
```

### 6.2 레코드 포맷

한 줄 = 하나의 이벤트. Newline-delimited JSON (NDJSON).

```json
{"event_id":"uuid","sim_time_ms":1234567890,"wall_time":"2026-04-03T10:30:00.123Z","event_type":"TaskCompleted","solution_id":"uuid","world_pack_hash":"sha256:...","robot_id":"uuid","mission_id":"uuid","task_id":"uuid","correlation_id":"uuid","producer":"core","payload":{...}}
```

### 6.3 쓰기 보장

| 항목 | 값 |
|------|-----|
| 동기화 | `fdatasync` 후 ACK 반환 |
| 순서 보장 | 단일 Writer (bounded channel Consumer) |
| crash-safe | fdatasync 완료된 레코드만 유효 |
| 무결성 검증 | 행 단위 CRC32 (선택, 레코드 끝에 `"_crc":"..."` 필드 추가) |

### 6.4 인덱스 파일 (.idx)

sim_time → 파일 오프셋 매핑. Replay 시 특정 sim_time부터 빠르게 탐색.

```
# sim_time_ms,file_offset
0,0
1000,4096
2000,8192
...
```

### 6.5 데이터 수명 정책

| 기간 | 상태 | 위치 |
|------|------|------|
| 0~90일 | 활성 | 원본 파일 (`events_{HH}.log`) |
| 90일~1년 | 아카이브 | zstd 압축 (`events_{YYYY-MM-DD}.log.zst`) |
| 1년 이후 | 삭제 | 정책에 따라 자동 삭제 |

---

## 7. 마이그레이션 전략

### 7.1 솔루션 서버 (PostgreSQL)

| 도구 | 선택지 |
|------|--------|
| 마이그레이션 도구 | `sqlx migrate` (Rust 네이티브 · 서버 기동 때 적용 · 파일은 바이너리에 내장) |
| 버전 관리 | `servers/solution/migrations/` 에 기준판 `0001_baseline.sql` + 그 뒤 순번 SQL 파일 |
| 롤백 | 없음(앞으로만) — 되돌림은 새 마이그레이션으로 |
| 합치기 | 릴리즈 때 DB 마다 기준판 하나로(Master #355 · 이월 B141) — `python deploy/squash_migrations.py <server>` 가 쌓인 파일로 기준판을 만들고, 옛 이력 적용본과 기준판 적용본의 스키마 · 시스템 행이 같아야 바꾼다. 무작위로 뽑는 시드 값(`server.id`)은 설치 때 뽑는 식으로 쓴다 |

- **#355 첫 합치기**: Solution 0001 – 0109(109 개) → `0001_baseline.sql`. 옛 파일은 git 이력(`10df8949` 이전)에 있다. 합친 뒤 옛 이력으로 마이그레이션된 DB 는 sqlx 가 기동을 거부하므로 다시 만든다.
- 시스템 규약 본문은 기준판의 `INSERT INTO public.protocols` 행에 `$j$…$j$` 로 든다 — 시험은 `probe_world::protocol::seeded_body(기준판, 이름)` 으로 읽는다.

### 7.2 관제 서버 (TimescaleDB)

```
migrations/
  001_enable_timescaledb.sql         -- CREATE EXTENSION IF NOT EXISTS timescaledb;
  002_create_probe_events.sql        -- hypertable + 인덱스 + 압축/retention
  003_create_robot_states.sql        -- hypertable + 인덱스 + 압축/retention
  004_create_missions_tasks.sql
  005_create_order_tracking.sql
  006_create_traffic_incidents.sql
  007_create_resource_leases.sql
  008_create_energy_schedules.sql
  009_create_run_bundles.sql
  010_create_kpi_reports.sql
  011_create_snapshots.sql
  012_create_continuous_aggregates.sql
```

### 7.3 호환성 원칙

| 버전 | 변경 유형 | 허용 |
|------|----------|------|
| Forward | 컬럼 추가 (DEFAULT 값) | 허용 |
| Forward | 테이블 추가 | 허용 |
| Forward | 컬럼 삭제 | 2단계 (먼저 사용 중단 → 다음 버전에서 삭제) |
| Backward | 컬럼 타입 변경 | 마이그레이션 스크립트 + 데이터 변환 |

---

## 8. 가정 (Assumptions)

| ID | 가정 | 영향 |
|----|------|------|
| ASM-DATA-001 | 솔루션 서버와 관제 서버는 별도 PostgreSQL 인스턴스를 사용한다 | DB 간 조인 불가, gRPC로 데이터 교환 |
| ASM-DATA-002 | TimescaleDB 커뮤니티 에디션 (Apache-2.0)으로 충분하다 | 멀티노드 기능 불필요 (단일 서버) |
| ASM-DATA-003 | 초당 10,000 이벤트는 Redis Stream → 마이크로배치 → TimescaleDB INSERT로 처리 가능하다 | NFR-PERF-004 |
| ASM-DATA-004 | 300대 × 1Hz State Time-series는 TimescaleDB 단일 노드로 처리 가능하다 | NFR-PERF-005 |
| ASM-DATA-005 | 로봇별 독립 SQLite 파일은 시뮬레이션에서 가상 로봇 N개에도 적용된다 | 가상 로봇별 in-memory SQLite 가능 |
| ASM-DATA-006 | ~~Redis maxmemory 512MB로 300대 규모 버퍼/캐시에 충분하다~~ **반증(#404)** — 스트림이 로봇 수에 비례(로봇당 ≈ 0.55 MB/분) · 300 대 10 분 보관 ≈ 1.65 GB | §4.4 메모리 예산 참조 |

---

## 9. 미확정 사항 (Open Questions)

| ID | 항목 | 질문 | 상태 |
|----|------|------|------|
| OQ-DATA-001 | Event Log 파일 CRC | 행 단위 CRC32를 기본 적용할지, 선택적으로 할지 | Open |
| OQ-DATA-002 | Snapshot 저장 방식 | JSONB(DB) vs 파일(Run Bundle 디렉토리) — 크기에 따라 결정 | Open |
| OQ-DATA-003 | 시뮬레이션 가상 로봇 SQLite | 디스크 파일 vs in-memory — 성능/재현성 트레이드오프 | Open |
| OQ-DATA-004 | Continuous Aggregation 세분화 | 분 단위 외 시간/일 단위 집계 뷰 추가 여부 | Deferred |

---

## 10. 관련 근거 / 출처 (Evidence & Sources)

| ID | 근거 | 출처 문서 | 비고 |
|----|------|----------|------|
| SRC-001 | Event Log 이중 저장 아키텍처 | ADR-003, INT-002 | File + Redis + TimescaleDB 3계층 |
| SRC-002 | 저장소별 기술 선정 근거 | tech_stack.md (CON-002~006) | |
| SRC-003 | 도메인 엔티티 → 테이블 매핑 | domain_model.md v1.1 (19 Aggregates) | |
| SRC-004 | REST/gRPC 엔드포인트 → 스키마 요구 | interface_contract.md v1.0 | |
| SRC-005 | 성능 요구사항 | requirement_spec.md (NFR-PERF-004~005) | |
| SRC-006 | 데이터 수명 정책 | INT-002 §2, functional_spec.md S-FLT-04 | 90일 → 압축 → 1년 삭제 |
