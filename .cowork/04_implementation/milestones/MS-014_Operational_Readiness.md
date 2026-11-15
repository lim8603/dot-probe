# MS-014 — 운영 준비 (Verify)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#218)** — 트리거 = **#290 축별 재걸기**(관측성 = TASK-211 S5 전 · 되돌리기 = TASK-211 S6 · 설치 절차 · 설정 = 첫 출시 준비 · ADR-093) |
| 단계 | Verify |
| Intent | INT-001~007 |
| 유래 | [PROP-004](../../members/lim8603/proposals/PROP-004_operational_readiness_triggers.md) Approved(#218) |
| 트리거 | ~~첫 현장 파일럿 설치 계획이 잡힐 때~~ → **#290 축별로 다시 건다(ADR-093 D1 · D8 — 파일럿은 기다리지 않는다)**: ① 관측성 = **TASK-211 S5(장시간 72 h) 착수 전**(장시간 판정의 도구 · 이월 B110 ② `metrics` ↔ OpenTelemetry 결정 포함) ② 백업 · 복구 = 업그레이드 실패 되돌리기는 **TASK-211 S6(F)** · 무엇을 · 얼마나 자주 · 어디로(설치 절차)는 **첫 출시 준비** ③ 설정 통합 = **첫 출시 준비**(단 TASK-210 S0 에서 새 서버 env 명명만 먼저 맞춘다) ④ 이월 B31 = 무중단 재적재는 TASK-211 S5 · S6 · 회전 절차 문서는 첫 출시 준비 · 실물 현장이 먼저 오면(공개 뒤 포함) 그때 전부 당긴다 |

## 축

| 축 | 범위 | 이미 다른 곳이 가져간 것 |
|---|---|---|
| 관측성(CON-011) | 요청 → 플러그인 → 어댑터 → 로봇 추적(`tracing` → OpenTelemetry) · 메트릭(Prometheus 노출 · KPI 정의) · grafana · influxdb 컨테이너와 `probe-recording-influxdb` 거취 | 전 서버 헬스 · 준비 엔드포인트 중 Fleet = TASK-193 R2(`GET /status`) |
| 백업 · 복구 | Solution PostgreSQL · MCAP 녹화 · OTA · 지도 저장소 · 인증서 재료 · 업그레이드 실패 시 되돌리기 | 관제 원장 DB 복제 · 승격 = TASK-193 R11 · R14 |
| 설정 통합 | 서버별 env 전수 · 명명 규칙 · 기본값 · 필수 여부 · 기동 시 검증과 유효 설정 로그 · 설치 산출물 일치 | PROP-003 B1 · A2 |

트리거가 당겨지면 첫 작업 = 세 축 각각 코드 실사(설계 결정 ↔ 코드 대조) → 결과를 Task 로 쪼갠다.
