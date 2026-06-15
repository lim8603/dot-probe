# TASK-127D — TASK-086 DeviceFactory (긴급 스프린트 마무리)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-127D (= TASK-086 본작업, 긴급 스프린트 컨텍스트) |
| 관련 Milestone | MS-010 (Device & Attachment Framework) Phase 3 |
| 관련 Intent | INT-003 |
| Phase 시리즈 | 127A → 127B → 127C (선행) → **127D (본)** |
| 담당 | Forge |
| 상태 | **Cancelled (2026-04-25 #060)** — TASK-128 (Architecture Refactoring) 산하로 흡수 |
| 의존 | TASK-127C (device 크레이트 구조 확정), TASK-082 (Done), TASK-081A/B/C (Done) |
| 시작 시점 | 127C 완료 직후 (취소됨) |
| Cancel 시점 | 2026-04-25 #060 |
| 참조 | ADR-006 §5 (설정 기반 조립), task_registry TASK-086 행, #060 (Cancel) |
| Cancel 사유 | DeviceFactory 의 구조가 device 크레이트 구조 (TASK-127C, Cancelled) + Hexagonal 룰북 (TASK-128) 의 직접 산물. 룰북 미정 상태 진행 시 새 stale precedent 위험. TASK-128 룰북 확정 후 MS-010 Phase 3 재계획 시 본 작업 재정의. |

---

## 의도

**deferred 부채가 정리되고 device 크레이트 구조가 hard reset 된 깨끗한 토대 위에서** TASK-086 DeviceFactory 본 작업 진입.

긴급 스프린트의 마무리 단계 — 본 TASK 가 끝나면 누적 부채 해소 + MS-010 Phase 3 진입 완료.

---

## 범위

- `ModelConfig.toml` 파싱 → 슬롯별 driver 인스턴스 조립
- `DeviceFactory` (또는 `AlgoFactory` 동반) — trait object 조립 책임
- `Box<dyn BmsPort>`, `Box<dyn ContactorPort>`, ... 등 12+ 슬롯 dispatch
- DeviceManager 와의 통합 (TASK-082 산출물 활용)
- Stub driver 등록 + (있다면) plugins/devices/ 의 실제 driver 등록 hook

---

## 본질 결정 (착수 시 Essence Q&A — 개수 미정, 본질 본위)

### 잠정 후보 (착수 시점에 추가/삭제)

- 설정 형식: TOML 스키마 어떻게? (`[robot.devices.bms.driver = "linak-v2"]` 형태?)
- Driver 등록 방식: 정적 match arm vs 동적 registry?
- Feature flag 통합: `#[cfg(feature = "bms-linak")]` cfg-gated registration?
- 에러 처리: missing driver / config schema mismatch / instantiation failure
- Probe Stub vs 실제 driver 우선순위
- 신규 슬롯 추가 시 Factory 갱신 절차
- 127C 결정 (단일 vs 그룹 vs 분리) 에 따른 Factory import 구조

---

## 산출물 (예상)

- `core/probe-runtime/src/device_factory.rs` (또는 별도 크레이트)
- `ModelConfig` 파싱 코드
- 단위 테스트: 각 슬롯 dispatch / 미등록 driver 에러 / 잘못된 config 에러
- 통합 테스트: ModelConfig.toml → DeviceManager 등록 → DeviceTask cycle 동작
- ADR-006 §5 준수 검증

---

## 검증 기준

- [ ] Essence Q 전부 Human 승인
- [ ] Factory 가 12+ 슬롯 dispatch 동작 (Stub driver 기준)
- [ ] ModelConfig.toml schema 문서화
- [ ] 신규 슬롯 추가 시 변경점 명확 (절차 문서화)
- [ ] workspace tests +N (단위 + 통합)
- [ ] clippy 0 / fmt clean
- [ ] task_registry TASK-086 → Done 전환

---

## 본 TASK 후 (긴급 스프린트 종료)

- TASK-127A~D 4개 안에 누적 부채 전량 해소 + DeviceFactory 진입 완료 → 긴급 스프린트 성공 (Human 평가 기준)
- 다음 후보: TASK-087 (probe-device-virtual) / TASK-088 (Robot Server 단일 바이너리) / TASK-014 (PostgreSQL) / MS-005 등
