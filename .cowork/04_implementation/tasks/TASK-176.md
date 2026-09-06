# TASK-176 — 기준정보 보강 (디자인 1차 수정 계약 ②③④⑤⑥)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#189)** — 서버 계약 Done (#188 · ⑧ #189) · **화면 = 사용자 · 조직 · 운반물 슬라이스 Done (#189)** · 남은 화면 = → 로봇(종류 칩 · 제안 입력 · 배치 다이얼로그) → 설비 → 셀 배열 컴포넌트(B 시안 반입 완료 · TASK-177 과 조각 공유) → 배경 → 작업지시서·작업양식 다이얼로그 → 안내 드로어 · **Master 판정 #190** = 셀 배열 규칙(개별 셀 삭제 없음 · `enabled`, ADR-066 Amendment 1) · ⑨ 배치 접두어 기본값(전역 설정) · ⑥ 배경 설명 = **배경 속성**(버전 설명 범위 = Master 확인 대기) |
| 담당 | Forge + Lux |
| Milestone | MS-007 (Solution Client) |
| Intent | INT-005 |
| 선행 | 시안 = `design/` 마스터 1차 수정본(#187 반입: `RobotMasterDetail` · `UserMasterDetail` · `MapMasterDetail` · `SolutionDetailFrame` · `SolutionListView` · `EquipMasterDetail`) |
| 후행 | 디자인 2차 요청(예정) |
| 유래 | `design/design-context.md` §🧭 마스터 요청 — 1차 수정 「계약 요청(구현 몫)」 표 + §구현 답 확정 |

---

## 슬라이스

| # | 계약 | 지금 있는 것 | 만들 것 | 상태 |
|---|---|---|---|---|
| ② | 로봇 모델 생성 — 치수 W/D/H(mm) · 최대 적재(kg) · 배터리 · 통신 | `robot_models{name, manufacturer_id, robot_type, capabilities, capability_params, kinematics_model, localization_strategy}` | 컬럼 신설(**수치 + 단위 분리 저장**: `width_mm`·`depth_mm`·`height_mm`·`max_payload_kg`·`battery`·`comm`) + `UpsertRobotModel` + 모델 추가 다이얼로그(시안) + 상세 편집/저장 토글 | **서버 Done (#188)** — `width_mm`·`depth_mm`·`height_mm`·`max_payload_kg`·`battery`·`comm`·`robot_kind`(mobile/fixed/humanoid/quadruped)·`payload_slots`(CellArray) + `GET /robot-models/field-values/{battery|comm}` · 화면 Planned(A 회신 뒤) |
| ③ | 인스턴스 **배치 생성** — 접두어 + 시작 번호 + 수량 → 시리얼 n건 | `POST /robot-instances` 한 건씩(`serial_number` UNIQUE) | `POST /robot-instances/batch {model_id, organization_id?, serial_prefix, start_no, count}` = 전건 성공 아니면 0건(트랜잭션 · 충돌 시 409 + 충돌 시리얼) + 다이얼로그(미리보기 4건 + 「외 n건」) · 초기 위치 X/Y/θ 세 칸 | **서버 Done (#188)** — `POST /robot-instances/batch` · `/equipments/batch` · `/payload-instances/batch`(추적 타입만 · 422) = `SerialSpec{serial_prefix, start_no, count, digits?}` · 전건 아니면 0건 · 409 에 겹친 시리얼 목록 · 화면 Planned |
| ④ | 솔루션 로봇 배정 = 기준정보 로봇 인스턴스(확인 완료 — 같은 것) | `robot_assignments[{model_id, count}|{model_id, instances[]}]` 저장만 | ~~서버 검증(`instances` 존재 · 모델 일치 · 422)~~ **#187 Done**(`validate_assignments` · `tests/assignments.rs`) + 화면 실 목록 피커(`GET /robot-instances?filter[model_id]&filter[organization_id]`) — `*` 칸 해소 · 시안 = `SolutionDetailFrame` 피커(#187 회신) | 서버 Done · 화면 Planned |
| ⑤ | 사용자 행위 이력 — `GET /users/{id}/activities`(시각 · 구분 · 행위 · 대상 · 결과) | `audit_log(user_id, action, target_type, target_id, detail, ip, created_at)` · 기록 = `user.*` · `solution.*` | 엔드포인트(페이지 · 구분 필터) + ~~**로그인 감사 기록**~~ **#187 Done**(`auth.login` · `auth.login_failed{reason, failures}` · 없는 사용자명은 미기록) + 구분 매핑(로그인 / 조작 / 권한 = `user.update` role 변경) + 사용자 상세 「사용자 이력」 절 | **서버 Done (#188)** — `GET /users/{id}/activities?kind=login|action|permission`(audit_log · user_id = 행위자 · 구분은 SQL CASE · `user.update` 에 `role_changed` 기록) + `contact` 컬럼 + `PUT /users/{id}/lock`(무기한 `locked_until`) + `PUT /users/{id}/password`(관리자 지정 · 메일 없음) · **화면 Done (#189)** — `UsersView` 연락처(폼 · 속성) · 헤더 액션(비밀번호 변경 다이얼로그 · 잠금/해제 토글 · 자기 계정 잠금 비활성) · 상태 칩(활성/잠금/삭제됨) · 무기한 잠금 표기 · 「사용자 이력」 절(구분 칩 · 표 · 더 보기) · 역할 칩 잠금(#189 규칙) · `MasterDetailShell.actions` 슬롯 신설 · 로케일 3종 · e2e users 9(신규 2) |
| ⑥ | 배경 버전 **설명**(발행 시 필수) | `map_versions` 에 설명 없음 | `map_versions.description` + `PublishMapVersion.description`(필수) + 위저드 발행 단계 · 버전 계열 「설명」 칸(옛 행 = 「설명 없음」) — **TASK-175 S0 와 같은 컬럼**(먼저 하는 쪽이 만든다) | **서버 Done (#188, TASK-175 S0)** — `map_versions.description` · 편집기/복원 필수 · 위저드는 S1 에서 필수 전환 · 위저드 발행 단계 칸 = 화면 Planned. ⚠ **Master #190 판정 5 = 설명은 배경 속성**(`maps.description` 신설 · 버전 프로세스 무관 — A 시안 「배경 설명」 칸과 같은 자리). **Master 결정 「버전 설명 제거」(#190 · ADR-064/065 Amendment 1)** = 넷 전부 · 버전 행 = 버전 · 시각 · 발행자 · 출처 · 참조 n. 배경 슬라이스에서: **0050**(`maps.description` + `map_versions.description` 제거 + `restored_from`) · `required_description` 제거 · 발행 3종 · 복원 본문에서 `description` 삭제 · openapi/gen:api · 위저드 · 「+ 추가」 다이얼로그 「배경 설명」 칸 = `maps.description` |
| ⑧ | **운반물 타입 계약 + 고정 로봇 반경(A 회신 #188 에서 드러남)** | `payloads{material, weight_kg, volume_m3, handling_notes, instance_tracking}` · `robot_models` 에 반경 없음 | `payloads.length_mm/width_mm/height_mm · handling · label_rule` + `GET /payloads/field-values/{material|handling|label_rule}` · `robot_models.reach_mm`(고정 계열 「작업 반경」 = 모델 속성 · 「베이스 방향」 = `seed_pose.theta`) | **Done (#189)** — 0049(`payloads.length_mm/width_mm/height_mm · handling · label_rule` · `robot_models.reach_mm`) · `GET /payloads/field-values/{material|handling|label_rule}` · validate(양수) · 테스트 `payload_dimensions_handling_label_rule_and_field_values` · 화면 = 타입 폼 치수 3칸(mm) + 핸들링/라벨 규칙 **제안 입력**(`SuggestField` 공용) · 상세 속성(치수 · 중량 · 핸들링 · 라벨 규칙 · 재질 · 부피 · 등록일) · 제목 옆 추적 칩 · 목록 「규격」 열 · 개체 추가 = **일괄 다이얼로그**(`BatchCreateDialog` 공용 · 접두어/시작 번호/수량/조직 · 미리보기 · `digits` = 적은 자릿수) · e2e payloads 갱신. 로봇 화면의 `reach_mm` 칸은 로봇 슬라이스 |
| ⑨ | **배치 접두어 기본값(Master #190 판정 8)** — 접두어는 사용자 입력(없으면 기본값 제공) · 사용자 입력이 없는 경로(API)는 **솔루션 서버 전역 설정**의 값 | `SerialSpec.serial_prefix` 필수(빈 값 422) · 전역 설정 테이블 없음 | 전역 설정 키-값(`solution_settings` · 관리자 이상 `GET/PUT /settings`) + `batch.default_prefix.{robot|equipment|payload}` 시드 + `serial_prefix` 생략 시 그 값 + `BatchCreateDialog` 접두어 프리필(기본값 표시 · 고칠 수 있음) | Planned — 로봇 슬라이스에서 |
| 셀 배열 | **편집 규칙(Master #190 판정 9 · ADR-066 Amendment 1)** — 개별 셀 삭제 없음(＋/－ 행 · 열 · 단만) · 셀 「사용」 토글(`Cell.enabled`) · 비활성 셀 = 글자 + 도형 | probe-world `CellArray`(cells 누락 허용 · `enabled` 없음) | `Cell.enabled` + `validate` 전수 존재 검사 + `CellArrayField`(가감 6버튼 · 셀 고르기 → 별칭 · 사용 토글 · 요약 「n칸 · r×c · l단 · 비활성 k」) — 시안 = §🎨 셀 · 포트 사용 여부(다음 판) · 시안 전엔 최소 토글로 tracer | Planned — 로봇 · 설비 슬라이스 |
| 공통 | 합성 입력 금지(축마다 한 칸) · 수치 입력 단위 태그 · 설비 타입 치수 W/D/H 세 칸 | `equipment_types` 치수 한 칸 문자열? (실사 필요) | 실사 뒤 결정 | Planned |

## 서버 계약 실물 (#188)

- **0047** = 위 컬럼들 + `equipment_types.ports`(CellArray · 시스템 종류 시드: Conveyor·Workstation·SwapStation 1×1) + `equipment_type_rows` 뷰 재생성 + `users.contact`.
- **CellArray** = probe-world `cell_array.rs`(ADR-066 · `from_dims` · 기본 id `A1`/`A1-L2` · `validate` = 범위·중복 id·중복 위치·선언만 있고 셀 없음 거부) · 솔루션은 JSONB `Value` 로 받아 `validate_cell_array` 로 검사.
- 배치 생성 = `entities/batch.rs`(`MAX_BATCH` 500 · `digits` 기본 = 입력한 시작 번호 폭). 설비 배치는 `name` 을 시리얼처럼 채번한다(설비에 시리얼 컬럼 없음).
- 인가 스윕 `tests/authz_sweep.rs` EXPECTED 에 7 라우트(배치 3 · 벡터/빈/복원 3 · 잠금/비밀번호 2 = 전부 Administrator) + 본문 매핑.
- 테스트 `tests/master_batch.rs` 5건(모델 확장·검증 422·kind 필터·제안 목록 / 로봇 배치 all-or-nothing / 설비 배치 / 운반물 배치 = 추적 타입만 / 사용자 연락처·잠금 423·비밀번호 변경·이력 구분 3종).
- **미룬 것** = ~~조직 `contact→location` · `notes→description`~~ **#189 조직 슬라이스 Done**(0048 rename · 와이어 · 클라 · e2e · 시드 — 상세 = 코드 · 위치 · 생성일 · 설명 4칸 + 부제 「코드 · 생성일」 + 머리 「삭제」 액션 · 인라인 편집 토글은 TASK-177 S1 공통 조각) · 설비 배치 시 포트 자동 생성(ADR-066 결정 4 — C 회신 뒤 편집기 배치 탭과 함께) · 운반물 인식 능력 카탈로그 항목.

## 디자인 A 회신 (#188 반입)

- 시안 10 + `icon-map.md` §12 도착 · 답 = 참조 솔루션 한 이름 「참조 솔루션」 · 로봇 종류 = 다이얼로그 하나(계열 칩 + 세부) · 인스턴스 칸은 모델 계열이 정함(이동 = X·Y·θ / 고정 = X·Y·베이스 방향·작업 반경) · 페이지 안내 = 우측 드로어 380 + 못 본 공지 점 · 셀 배열 = 격자 썸네일(단마다 나란히).
- **갈린 곳 1** = 시안 RBAC 표가 매니저 > 개발자로 그려짐 → 코드 사다리(개발자 ⊃ 관리자 ⊃ 매니저 ⊃ 오퍼레이터)대로 되돌리라고 답함(다음 판).
- **재발급판(#189 반입, 2026-09-06)** = 역할표 되돌림 완료(권한 5줄 × 필요 등급 = 코드 판정식 그대로 · 갈림 종결) · 셀 키 미리보기 `A1-L2` · 작업 반경 = 모델 다이얼로그(고정 계열만) · 베이스 방향 축 `θ`. 구현 답: 역할 상한 없음(관리자 이상 · 4종 어휘 검사만 · 조직별 상한 없음 → 잠금 칩 없음) · 셀 `label` 계약 있음(B 판에 별칭 칸 청함) · ⑧ Planned 확인.
- **역할 부여 규칙(Master #189 답변 · 같은 세션 구현 ✅)** = 자기 등급 이하만 부여 · 개발자 등급은 개발자만 · 자기보다 높은 계정은 편집 불가. 서버 `auth::require_role_within_reach`(403) → users create/update(대상 현재 등급도 검사) · 테스트 `role_assignment_stays_within_actor_reach` · 클라 `UsersView` 역할 셀렉트 잠금 + 행/상세 편집 게이트 `withinReach` + 도움말 로케일 3종. 디자인에 「잠긴 칩」 자리를 B 판에 청함. 〔남은 판단〕 잠금·비밀번호·삭제는 대상 등급 검사 없음(결정 범위 밖 · 필요하면 같은 헬퍼 한 줄).
- 화면 구현 순서(권고) = 로봇(셀 배열 컴포넌트 · 종류 · 제안 입력 · 배치 다이얼로그) → 설비(포트 배열 · 배치) → 운반물(⑧ 서버 포함) → 사용자(연락처 · 잠금 · 비밀번호 · 이력) → 배경(추가 = 임포트 흡수 + 빈 배경) → 조직(컬럼 rename) → 작업지시서 · 작업양식 다이얼로그 → 페이지 안내 드로어(공통) · 참조 솔루션 공통 표.

## 메모

- ① 솔루션 생성(조직 필수 화면 규칙 · 배경 버전 핀)은 **#187 Done**(dd95165e) — 이 TASK 범위 밖.
- ~~디자인 2차 요청이 예정돼 있다(회신 문구). 2차가 오면 이 표에 합류.~~ **#188 2차 요청 A 를 냈다**(`design-context.md` §🎨 2차 마스터 수정 A). 이 TASK 에 더해지는 것 = ② 로봇 모델에 **적재 자리 `payload_slots: CellArray`**(ADR-066) · **로봇 종류**(이동/고정/휴머노이드/4족 — 종류별 인스턴스 칸은 디자인 판단 B) · 배터리/통신 = **제안 + 새 값 입력**(기존 값 목록 API) · ③ 배치 생성을 **설비 · 운반물 인스턴스에도**(운반물은 `instance_tracking` 타입만) · ⑤ 사용자 **연락처 컬럼 · 비밀번호 변경 · 잠금/해제 엔드포인트**(메일 없음) · 조직 `contact→location` · `notes→description` 의미 변경 · 설비 타입 **전원/인터페이스 제거 · `ports: CellArray`** + 종류별 시드 · 배경 추가 = 임포트 흡수 + **빈 배경 v1**(W×H) + `maps.description`. 서버 계약은 A 회신 전 착수 가능, 화면은 회신 뒤.
