# TASK-235 — 시스템 기준정보를 영문 키로, 화면은 로캘 라벨로 (ADR-076 D4)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#357)** — Master 「그렇게 가자」 · S0 – S3 구현 · 남음 = §3 결정 둘 |
| 담당 | Forge + Lux + Sage |
| Milestone | MS-007 |
| Intent | INT-002 |
| 유래 | #357 Master 물음 「`servers/solution/tests/protocols.rs` 에 한글과 영어가 섞여 있다 — 영어가 낫지 않나」 → 한글은 시험 코드가 아니라 시드 데이터(시스템 규약 이름)였다 · ADR-076 D4 가 이미 「시드 값은 영문 · 클라이언트가 안정 키로 로캘 라벨 · 없으면 저장된 값」으로 정해 두었고 시스템 규약 · 로봇 모델 · 운반물 시드가 아직 따르지 않음 |
| 관련 | ADR-076 D4 · ADR-102 D3(문 IR · RF 쌍둥이) · `servers/solution/migrations/` · `client/src/locales/{ko,en,zh}/` |

## 1. 범위 (기준판 실측 #357)

| 표 | 시스템 행 | 한글 |
|---|---|---|
| `protocols` | 10(문 RF 쌍둥이 포함) | 이름 + 본문의 단계 · 갈래 이름(서로 다른 문자열 106) |
| `protocol_versions` | 19 | 판마다 이름 · 본문 사본 — **이력은 고치지 않는다**(ADR-076 D3 의 「저장된 판정은 고치지 않는다」와 같은 쪽) |
| `robot_models` | 7 | 이름(`범용 지게차` 등) |
| `payloads` | 2 | 이름(`범용 운반물 …`) |

- 같은 이름을 문자열로 찾는 코드 · 시험 = 18 파일(로봇 · 관제 · 핸드셰이크 · e2e · `overlayTypes.test.ts` 포함) — S0 에서 전수.

## 1.1 S0 실사 결과 (#357)

- 본문의 한글 = 단계 · 갈래 `name` 31 개뿐(신호 이름 · 갈래 키는 이미 영문). 앞의 106 은 이력 판까지 센 수.
- **제품 코드는 이름에 기대지 않는다** — 이름으로 찾는 자리 = 시험 · e2e 19 파일 77 곳(Solution 시험 27 · e2e 15 · 로봇 · 핸드셰이크 · 가상 PIO 시험 · conduit · `overlayTypes.test.ts`).
- **선례 = 시스템 설비 종류**: 저장 = 영문(`'Charger'`) · 콘솔 = `t('equipments.kinds.<값>', { defaultValue: 값 })`. 같은 관용구를 규약 · 로봇 모델 · 운반물 · 시스템 규약의 단계 이름으로 넓힌다 — 키 = 저장된 영문 이름 · 시스템 행일 때만 · 없으면 저장된 값.
- 시험이 표준 본문을 읽는 `probe_world::protocol::seeded_body` 는 기준판 `INSERT` 만 읽는다 → 마이그레이션을 차례로 이어 읽고 **마지막 판**(`UPDATE public.protocols` 포함)을 쓰게 넓힌다.
- 영문 이름: 규약 = `Probe standard transfer IR` 꼴(템플릿 낱말 transfer · load · bidirectional · door · charger · signal-less transfer) · 로봇 모델 = `Generic AMR` 꼴 · 운반물 = `Generic payload (tracked)` · `(untracked)`.

## 2. 조각

| 조각 | 내용 |
|---|---|
| **S0** 실사 | 이름으로 찾는 자리 전수(Rust · TS · Python · 시드 생성기 · `data/site_knowledge`) · 콘솔이 시스템 행 이름 · 단계 이름을 보이는 자리 · 키 꼴(예: 규약 `system.protocols.<key>.name` · 단계 `…stages.<index>`) 확정 |
| **S1** 마이그레이션 | 시스템 행 이름 → 영문(`Probe standard transfer IR` 꼴) · 본문 단계 이름 → 영문(규약마다 새 판 · 핀이 옛 판을 쥐면 그대로) · 이력 행은 그대로 |
| **S2** 콘솔 | 시스템 행 · 시스템 규약 단계의 로캘 라벨(ko · en · zh) · 키 없으면 저장된 값 · 복제한 규약은 사용자 데이터(번역하지 않음) |
| **S3** 시험 · 코드 | 이름으로 찾던 자리를 영문 이름으로 · 시험의 한글 문자열 0(화면 문구 선택자 e2e 는 예외 — ko 로캘 검사) |

## 3. 구현 (#357) · 남은 결정

- S1 = `0003_system_rows_in_english.sql`(규약 10 판 +1 · 로봇 모델 7 · 운반물 2 · 이력 판은 옛 이름 그대로) · 시험용 `probe_world::seeded::{SOLUTION_MIGRATIONS, standard_body}`(기능 `seeded-protocols` · 마이그레이션을 이어 읽고 마지막 판) · 빠진 마이그레이션은 Solution 시험이 잡음.
- S2 = `client/src/lib/systemNames.ts`(`systemName` · `systemStageName` — 시스템 행일 때만 · 없으면 저장된 값) · 규약 목록 · 상세 · 단계 격자 · 갈래 제목 · 템플릿 고르기 · 복제 대화상자 · 포트 규약 칸 · 레이아웃 편집기 · 로봇 모델 · 개체 · 운반물 · 개체 화면 · 로캘 `systemNames` · `systemStages`(ko · en · zh) · 「템플릿에서 새 규약」은 단계 이름을 보는 사람의 라벨로 복사.
- S3 = 시험 19 파일 영문 이름 · e2e 는 한국어 라벨을 그대로 기대(검색어만 저장된 영문 이름).
- **결정 ① 목록 검색**: 서버 `filter[name]` 은 저장된 이름에 `ILIKE` — 한국어 화면에서 「이재」로 찾으면 시스템 규약이 나오지 않는다(시스템 설비 종류도 이미 같음). 권고 = 클라이언트가 검색어에 맞는 시스템 라벨의 영문 이름을 함께 보내고(`filter[name_in]` 꼴) 서버가 OR 로 받는다.
- **결정 ② 서버 복제**: `/protocols/{id}/clone` 은 본문을 서버가 그대로 복사 → 시스템 규약을 복제한 조직 규약은 단계 이름이 영문. 권고 = 복제 요청에 보는 사람의 단계 이름표(선택 칸)를 싣는다 — 「템플릿에서 새 규약」과 같은 결과.
