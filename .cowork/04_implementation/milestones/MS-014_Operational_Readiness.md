# MS-014 — 운영 준비 (Verify)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#218)** — 트리거 대기 |
| 단계 | Verify |
| Intent | INT-001~007 |
| 유래 | [PROP-004](../../members/lim8603/proposals/PROP-004_operational_readiness_triggers.md) Approved(#218) |
| 트리거 | **첫 현장 파일럿 설치 계획이 잡힐 때**(날짜가 생기는 순간) — 이월 B31(인증서 만료 감시 · 「첫 고객 사이트」)도 여기로 모은다 |

## 축

| 축 | 범위 | 이미 다른 곳이 가져간 것 |
|---|---|---|
| 관측성(CON-011) | 요청 → 플러그인 → 어댑터 → 로봇 추적(`tracing` → OpenTelemetry) · 메트릭(Prometheus 노출 · KPI 정의) · grafana · influxdb 컨테이너와 `probe-recording-influxdb` 거취 | 전 서버 헬스 · 준비 엔드포인트 중 Fleet = TASK-193 R2(`GET /status`) |
| 백업 · 복구 | Solution PostgreSQL · MCAP 녹화 · OTA · 지도 저장소 · 인증서 재료 · 업그레이드 실패 시 되돌리기 | 관제 원장 DB 복제 · 승격 = TASK-193 R11 · R14 |
| 설정 통합 | 서버별 env 전수 · 명명 규칙 · 기본값 · 필수 여부 · 기동 시 검증과 유효 설정 로그 · 설치 산출물 일치 | PROP-003 B1 · A2 |

트리거가 당겨지면 첫 작업 = 세 축 각각 코드 실사(설계 결정 ↔ 코드 대조) → 결과를 Task 로 쪼갠다.
