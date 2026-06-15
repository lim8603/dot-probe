# Deferred Decisions Inventory — 긴급 스프린트 TASK-127A 산출물

> **목적**: `.cowork/` 전반에서 결정만 되고 실행 미뤄진 항목을 식별하여 단일 인벤토리로 가시화.
> TASK-127B (Resolution) 가 즉시 실행 가능하도록 위치 / 영향 / 처리 후보까지 기록한다.
>
> **작성**: 2026-04-25 #058 (TASK-127A)
> **메타 배경**: 세션 #057 에서 deferred 결정 2건이 stale precedent 로 잘못 인용되어 새 결정의 토대를 무너뜨림. YAGNI 명목 deferred 누적의 메타 패턴을 가시화 → 처리.

---

## 인벤토리 요약

| ID | 제목 | 결정 시점 | 처리 우선순위 | 처리 후보 |
|----|------|----------|-------------|----------|
| **DD-001** | TASK-081D Cancelled 잔재 | 2026-04-25 #055 | 즉시 (127B 시작점) | **✅ Resolved (#059 B1)** — TASK-081D.md 본문 재작성, MS-010:235 갱신 |
| **DD-002** | adapter → interface 리네임 deferred | 2026-04-04 #022 | 즉시 (127B/C 토대) | **✅ Resolved (#061, 2026-06-15)** — Master 결정(crate+trait 모두 rename): `probe-adapter` → `ports/probe-fleet-interface`, `RobotAdapter` → `FleetInterfacePort`. 1432 tests 통과. impl 크레이트(probe-adapter-sim/vda5050) 명 rename 은 follow-up |
| **DD-003** | slot-common 크레이트 패턴 ADR-013 amendment 예정 | 메모리 등록 시점 | 다음 MS (MS-005~007 plugin 작성기) | **✅ Resolved (#059 B4)** — 외부 auto memory 갱신 (해제 트리거 명시 + Rule 2 적용). 인용 금지 |
| **DD-004** | ADR Amendment trail 누적 정책 적용 범위 미정 | 2026-04-25 #057 | 즉시 (127C 결정 전제) | **D2 전 ADR hard reset 정책화 결정 (#059)** — Rule 1 신규 ADR 즉시 적용. 기존 trail 은 127B Phase B3 (ADR-004/005/006/011/012) + 127C (ADR-013) 일괄 정리 |
| **DD-005** | probe-device 크레이트 분리 vs 영구 유지 amendment 번복 | ADR-013 2026-04-18 → 2026-04-25 | 즉시 (127C 1순위) | **127C 위임** — ADR-013 hard rewrite 시 두 amendment 박스 모두 제거. DD-001 stale 표기 정리는 #059 에서 완료 |
| **DD-006** | knowledge_base 인사이트 승격 후보 누적 | #051~#053 등 | 다음 세션 (Optional) | **stale 인벤토리 항목** — TASK-126 (Done 2026-04-25 #055) 으로 4건 승격 이미 완료. 본 인벤토리 작성 시 정보 누락. 처리 불필요 |

총 6건 (알려진 2건 + 신규 4건). 검증 기준 ≥5건 충족.

---

## DD-001 — TASK-081D Cancelled 잔재

| 필드 | 내용 |
|------|------|
| **결정 시점** | 2026-04-25 #055 |
| **결정 내용** | TASK-081D (probe-device 크레이트 해체) **Cancelled**. ADR-013 Amendment 2026-04-25 — device 슬롯은 `probe-device` 단일 크레이트 내 모듈로 영구 유지. 분리 실익 없음 (YAGNI) |
| **미실행 부채** | (a) `tasks/TASK-081D.md` 가 line 12 에 **"상태: **Planned**"** 잔재 (Cancelled 미반영) + 의존/Phase 시리즈 표기도 stale. (b) `milestones/MS-010_Device_Attachment_Framework.md:235` 의 "TASK-081D 로 분리 — MS-010 Phase 3 TASK-086 DeviceFactory 직전 목표" 잔재 (정확히 반대 결정 표기) |
| **현 영향** | 세션 #057 초입에 TASK-086 prerequisite 로 잘못 인용 — 새 device 크레이트 결정의 토대를 흔듦. 메타 패턴 표본 1번 |
| **처리 우선순위** | **즉시 (127B 시작점)** |
| **처리 후보** | A1 — task_registry/MS-010 milestone 의 **표면 status 는 Cancelled 로 정합** 되었으나 (line 60/170) **`tasks/TASK-081D.md` 본문 + MS-010:235 가 stale**. 일괄 정리: TASK-081D.md 상태 → Cancelled, 의존/Phase 시리즈 박스 제거, MS-010:235 문장 갱신 또는 삭제 |
| **위치 (정확 좌표)** | `.cowork/04_implementation/tasks/TASK-081D.md:12` (status), `:13` (의존), `:14` (목표 시점), `.cowork/04_implementation/milestones/MS-010_Device_Attachment_Framework.md:235` |

---

## DD-002 — adapter → interface 리네임 deferred

| 필드 | 내용 |
|------|------|
| **결정 시점** | 2026-04-04 #022 (추정 — Sage 리뷰 시점에 정확 시점 재확인) |
| **결정 내용** | `core/probe-adapter*` 명칭은 **외부 인터페이스 어댑터** 의미인데 hexagonal "Adapter" 와 충돌. **MS-011 시점에 `core/probe-interface*` 로 일괄 리네임** 예정 |
| **미실행 부채** | (a) `core/probe-adapter/`, `core/probe-adapter-sim/`, `core/probe-adapter-vda5050/` 3 크레이트 이름 잔존. (b) ADR-004:175/184/185 + ADR-006:202/227~229 + ADR-013:114/151/152 다이어그램 + ADR-013 Phase 1 mapping 표 등 다수 ADR 에 명칭 노출 |
| **현 영향** | 세션 #057 device 크레이트 결정에서 옵션 G (그룹 분할) 의 "이미 G 형태 codebase 선례" 로 잘못 인용 — `probe-adapter*` 가 "현 상태" 로 보였기 때문. 메타 패턴 표본 2번 |
| **처리 우선순위** | **즉시 (127B 처리 + 127C 토대)** |
| **처리 후보** | B1 즉시 실행 — MS-011 까지 미루지 말고 본 스프린트 안에서 리네임 (3 크레이트 + Cargo.toml + ADR 다이어그램). 영향 큼. <br> B2 명시적 deferred 재확인 — MS-011 트리거 못 박고 **새 결정의 precedent 로 사용 금지** 룰 추가. <br> B3 결정 철회 — 리네임 안 함, `probe-adapter` 유지로 ADR 보강 |
| **위치 (정확 좌표)** | `core/probe-adapter*` 3 크레이트, `ADR-004:175,184,185`, `ADR-006:202,227-229`, `ADR-013:114,151,152` |

---

## DD-003 — slot-common 크레이트 패턴 ADR-013 amendment 예정

| 필드 | 내용 |
|------|------|
| **결정 시점** | 메모리 `project_slot_common_pattern.md` 등록 시점 (정확일자 미기록 — Sage 리뷰 시 점검) |
| **결정 내용** | `algorithms/{slot}s/` 안에 common 크레이트가 필요한 패턴이 식별됨 → ADR-013 amendment 작성 예정 |
| **미실행 부채** | ADR-013 amendment 미작성. 메모리에 ⚠️ deferred 표기됨 (`MEMORY.md` line 17). 현재 plugin 작성 사례에서 적용된 곳 0 (사용처 미확정 → 패턴 자체의 필요성 검증 안 됨) |
| **현 영향** | 향후 plugin 작성 (MS-005~007 알고리즘 진입) 시 공통 코드 어디 둘지 미정. 즉시 영향은 낮음 (트리거 미발동) |
| **처리 우선순위** | **다음 MS (MS-005~007)** — 본 스프린트 범위 외, 단 **명시적 deferred 재확인** 으로 잔재화 방지 필수 |
| **처리 후보** | C1 ADR-013 amendment 작성 (현 시점 사례 0 으로 추상화 위험). <br> **C2 명시적 deferred 재확인** — "MS-005 첫 plugin 작성 시점까지 보류" 룰을 ADR-013 본문에 못 박음 (DD-002 와 동일 운영 룰 적용). <br> C3 패턴 확정 보류 — 메모리에 "사례 발생 시 재논의" 명시화 |
| **위치 (정확 좌표)** | `C:\Users\lim86\.claude\projects\D--GitHub-lim8603-probe\memory\MEMORY.md:17` (auto memory), `~\memory\project_slot_common_pattern.md`, `ADR-013` (amendment 예정 위치) — **외부 auto memory 시스템 (.cowork 외)** |

---

## DD-004 — ADR Amendment trail 누적 정책 적용 범위 미정

| 필드 | 내용 |
|------|------|
| **결정 시점** | 2026-04-25 #057 |
| **결정 내용** | "ADR 번복 amendment 누적 거부 → hard reset 방식". 단 적용 범위는 **TASK-127C (ADR-013 hard rewrite)** 한정으로만 명시됨. **다른 ADR 의 amendment trail 도 동일 정책으로 정리할지 미결정** |
| **미실행 부채** | (a) ADR-005 Amendment #1/#2/#3 누적 (5-grade 정합 / MotionEnvelope / Thermal). (b) ADR-006 Amendment 2026-04-16 (ADR-013 Phase 3 디렉토리 재배치). (c) ADR-012 Amendment 2026-04-25 (SafetyZonePort → ProtectiveStopPort 리네임). (d) ADR-013 Amendment 2026-04-16 / 2026-04-18 / 2026-04-25 (다중 누적 — 127C hard reset 대상으로 확정). (e) ADR-004 Amendment (2026-04-16 plugins/ 채택). (f) ADR-011 Amendment |
| **현 영향** | TASK-127C 가 ADR-013 만 hard reset 하면 다른 ADR 들의 amendment trail 은 그대로 유지 → 동일 메타 패턴 재발 위험. ADR-005 는 도메인 본질이 amendment 와 함께 진화한 케이스라 hard reset 부적절할 수도 있음 (구분 룰 필요) |
| **처리 우선순위** | **즉시 (127C 결정 전제)** — 127C 본격 작업 전에 정책 일반화 vs ADR-013 한정 결정 필요 |
| **처리 후보** | D1 **ADR-013 한정 hard reset** (현행) — 다른 ADR 은 amendment trail 보존. <br> D2 **전 ADR hard reset 정책화** — Amendment 박스 일괄 제거, 본문에 통합. 부담 큼. <br> D3 **신규 ADR 부터 룰 적용** — 기존 amendment trail 은 freeze, 향후 amendment 1회 등장 시점에 hard rewrite. 가장 현실적. <br> D4 **본질/우연 amendment 구분 룰** — 도메인 진화 (ADR-005 #1~#3) 는 trail 유지, 명명/위치 변경 (ADR-006/013) 은 hard reset |
| **위치 (정확 좌표)** | `ADR-004:160` (2026-04-10) / `ADR-005:108,156-158,162,244` (#1~#3) / `ADR-006:39,173,193` (2026-04-16) / `ADR-011:121` (2026-04-10) / `ADR-012:102,104` (2026-04-25) / `ADR-013:15,17,19,256,258` (2026-04-16/18/25 누적) |

---

## DD-005 — probe-device 크레이트 분리 vs 영구 유지 amendment 번복

| 필드 | 내용 |
|------|------|
| **결정 시점** | ADR-013 Amendment 2026-04-18 (분리 예정) → ADR-013 Amendment 2026-04-25 (영구 유지로 번복) |
| **결정 내용** | 2026-04-18: "device 슬롯은 신규 크레이트 신설 X, `probe-device::{slot}` 모듈로 시작 — MS-010 일괄 해체 시점에 분리" / 2026-04-25: "분리 실익 없음, **영구 유지**" — 7일 만에 결정 번복 |
| **미실행 부채** | ADR-013 에 두 amendment 박스가 **모두 잔존** — 18일 박스가 25일 박스로 무력화되었음에도 trail 누적. **본 스프린트 메타 패턴의 표본 그 자체** |
| **현 영향** | ADR-013 을 읽는 사람이 18일 amendment 를 "현 결정" 으로 오인할 가능성. TASK-081D Cancelled 와 직접 연결되어 DD-001 과 짝을 이룸 |
| **처리 우선순위** | **즉시 (127C 1순위 대상)** |
| **처리 후보** | E1 — TASK-127C ADR-013 hard rewrite 시 **두 amendment 박스 모두 제거** 후 본문에 "device 슬롯은 `probe-device` 단일 크레이트 모듈" 을 원래부터 그랬던 것처럼 통합 서술 |
| **위치 (정확 좌표)** | `ADR-013` Amendment 2026-04-18 / 2026-04-25 박스 (동일 ADR 내 2개) |

---

## DD-006 — knowledge_base 인사이트 승격 후보 누적

| 필드 | 내용 |
|------|------|
| **결정 시점** | 세션 #051~#053 등 다수 |
| **결정 내용** | 각 세션 마지막 "다음 작업 후보" 에 "knowledge_base 인사이트 승격" 이 반복 등장하지만 실제 승격 미실행 |
| **미실행 부채** | 후보 인사이트 명세가 분산되어 있음 (각 세션 로그 / TASK 문서 산재). 단일 후보 목록 부재 |
| **현 영향** | 영향 낮음 — knowledge_base 자체가 보조 산출물. 단 시간 경과 시 인사이트 fade 가능 |
| **처리 우선순위** | **다음 세션 (Optional)** — 본 스프린트 범위 외 |
| **처리 후보** | F1 다음 세션에서 후보 일괄 승격. <br> F2 deferred 명시화 — "MS-010 종료 시점에 일괄 처리" 트리거 못 박음 |
| **위치 (정확 좌표)** | 세션 로그 #051~#053 + project_state.md AI 핸드오프 메모 다수 |

---

## TASK-127B 인계 사항

본 인벤토리 작성 직후 **TASK-127B (Deferred Decision Resolution)** 가 즉시 사용:

- **DD-001 / DD-005**: 즉시 실행 (잔재 정리 + ADR-013 Amendment 박스 제거 — 단, 박스 제거는 127C hard rewrite 의 일부이므로 127B 는 stale 상태 표기만 정리)
- **DD-002**: 처리 후보 B1/B2/B3 중 Human 결정 필요 — 127B 시작 시 첫 결정 포인트
- **DD-003 / DD-006**: 명시적 deferred 재확인 (룰 추가)
- **DD-004**: 처리 후보 D1/D2/D3/D4 중 Human 결정 필요 — 127C 진입 전 결정 필수

---

## Sage 리뷰 결과 (2026-04-25 #058)

**검증**: Explore 서브에이전트로 5개 영역 (DD-002 시점 / ADR-004,011 amendment 좌표 / risk_register Open RSK / 외부 메모리 ⚠️ / TASK deps Done but Planned) 점검.

**결론**: **추가 누락 0건**. 6건이 cowork 전반의 deferred 결정을 완전 식별.

| ID | 검증 | 정확성 | 조치 |
|----|------|--------|------|
| DD-001 | OK | 정확 | 유지 |
| DD-002 | 부분 | 결정 시점 #022 추정 — Sage 가 세션 로그에서 명시적 결정 문장 미발견 | TASK-127B 시작 시 Human 재확인 (B1/B2/B3 결정 포인트) |
| DD-003 | OK | 정확 | 유지 |
| DD-004 | OK | 정확 — Sage 가 ADR-004:160 (2026-04-10) + ADR-011:121 (2026-04-10) 좌표 보강 완료 | 유지 |
| DD-005 | OK | 정확 | 유지 |
| DD-006 | 부분 | 좌표 정정 — `MEMORY.md` 가 `.cowork` 외 외부 auto memory (`C:\Users\lim86\.claude\...\memory\`) 임을 명시화 | 본 문서 좌표 갱신 완료 |

**risk_register Open RSK (010/011/012)**: 모두 명확한 trigger TASK/MS 매핑 보유 → 정상 risk 관리 상태, deferred 결정 아님 → 인벤토리 제외 정당.

**TASK 중 deps Done but Planned stale**: 0건 — TASK-081D 가 후보였으나 ADR-013 Amendment 2026-04-25 에서 Cancelled 명시 (DD-001/005 와 직접 연결).

**HC-2026-04-24-001 (SafetyZonePort 리네임)**: project_state.md line 135 에 Resolved (2026-04-25 #054) 확인됨 — 정상 마감.
