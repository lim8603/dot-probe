# Change Proposal

> Sage 리뷰 클론에 독립된 DB 테스트 티어를 제공하고, Sage가 그 티어의 실행과 종료를 맡는다.

---

| 항목 | 내용 |
| --- | --- |
| ID | `PROP-008` |
| 제안자 | Sage (GPT-6 Codex) — Master 요청(2026-09-28) |
| 대상 파일 | 신규 `deploy/docker-compose.review.yml`, `deploy/README.md`, `.cowork/members/lim8603/proposals/PROP-006_independent_review_clone.md` D4·D5, 리뷰 클론 전용 `REVIEWER.md`·`AGENTS.override.md` |
| 상태 | **Pending** |
| 제안일 | 2026-09-28 |
| 처리일 | |
| 처리자 | |
| 사유 | |

---

## 제안 내용

### 배경과 목표

- 현행 PROP-006 D4와 Sage 진입 계약은 주 개발 클론과 테스트 DB·포트·Compose 프로젝트가 겹치므로 리뷰 클론에서 DB 테스트, Docker, 서버 기동을 금지한다. 따라서 Sage의 DB 관련 지적은 정적 경로와 컴파일 근거로만 제출하고, 주 세션이 재현한다.
- `review_2026-09-28_001.md`의 승격 기록·인계·저장 규칙·마이그레이션 지연 지적처럼 DB 상태와 요청 순서가 결과를 가르는 경우, 독립 DB에서 회귀 조건을 직접 실행하면 확신도를 높이고 추가 결함을 찾을 수 있다. 단순히 기존 테스트를 전부 다시 돌리는 것만으로 그 조건들이 검증되지는 않는다.
- 같은 PC의 2026-09-28 확인값은 16코어/32스레드, RAM 64 GiB(당시 OS 여유 약 33.7 GiB), C: 여유 약 1.58 TB·D: 여유 약 1.75 TB였다. 리뷰 전용 DB 둘을 추가할 물리적 여유는 있어 보인다. Docker Desktop 엔진은 확인 시 꺼져 있어 Docker 할당량과 실제 동시 부하는 미측정이다.

**목표:** 주 개발 티어를 건드리지 않고 Sage가 자신이 관리하는 DB에서 통합 테스트와 요청별 회귀 테스트를 실행한다. 서버를 띄우는 e2e·이중화 드릴은 별도 단계로 둔다.

### 제안하는 격리 경계

| 자원 | 리뷰 전용 구성 | 확인할 것 |
| --- | --- | --- |
| Compose 프로젝트 | 신규 `deploy/docker-compose.review.yml`에 `name: probe-review-test` | 기존 `probe-data-tier`·`probe-execution-tier`와 다른 프로젝트. 기존 파일을 겹쳐 쓰거나 고정 `container_name`을 복사하지 않음 |
| Solution DB | PostgreSQL 16, DB `probe_solution_review_test`, 호스트 `127.0.0.1:15432` | `TEST_DATABASE_URL`은 리뷰 DB만 가리킴. 픽스처의 `_test` 이름 검사를 통과 |
| Fleet DB | TimescaleDB 2.30.1-pg16, DB `probe_fleet_review_test`, 호스트 `127.0.0.1:15433` | `TEST_FLEET_DATABASE_URL`은 리뷰 DB만 가리킴 |
| 데이터·통신 | 리뷰 프로젝트 전용 named volume·기본 네트워크 | 기존 `postgres-data`·`timescale-data` 볼륨 및 `probe-data-tier_default` 외부 네트워크를 참조하지 않음 |
| Redis | DB 통합 테스트에서 실제로 필요한 스위트가 확인될 때 리뷰 전용 `127.0.0.1:16379`로 추가 | 개발 Redis의 키·스트림에 닿지 않음 |
| 빌드 결과 | 리뷰 클론의 자체 `target/` | 주 클론과 바이너리·캐시 경합 없음. 디스크 사용량 관찰 |

`PROP-006` D4의 예시 DB명 `probe_solution_review`는 현재 테스트 픽스처가 요구하는 `_test` 접미사가 없어 그대로는 쓸 수 없다. 위 이름으로 명시해 실행 전에 잘못된 DB를 거절하게 한다.

### Sage 운영 계약

1. 주 세션이 Compose 파일·문서·리뷰 전용 진입 계약을 반영한다. Sage는 기존처럼 제품 코드와 공유 상태 문서를 고치지 않고 새 리뷰 보고서만 작성한다. 이 제안서 자체의 최초 반입은 아래 「전달」에 따른다.
2. Sage에게 **리뷰 전용 Compose 프로젝트에 한해** `up`, `ps`, `logs`, `down`과 DB 통합 테스트를 허용한다. 기존 `probe-data-tier`·`probe-execution-tier`의 기동·종료·볼륨 삭제는 Sage의 작업 범위에 넣지 않는다. `down --volumes`도 자동 정리 명령으로 사용하지 않는다.
3. 실행 전 Compose 설정을 렌더링해 프로젝트명·바인드 포트·볼륨·네트워크가 리뷰용인지 확인하고, 실제 연결 URL의 DB명이 `_test`로 끝나는지 확인한다. 테스트에는 `PROBE_REQUIRE_DB=1`을 넣어 DB 부재에 따른 조용한 스킵을 실패로 바꾼다.
4. 해당 리뷰 범위에 맞는 DB 스위트와 재현 테스트를 실행한다. 보고서에는 **실행한 명령·DB 주소(비밀값 제외)·통과/실패·재현하지 않은 조건**을 구분해 적는다. 테스트 실패가 기존 오염 또는 환경 문제이면 결함으로 단정하지 않는다.
5. 정적 리뷰와 허용 빌드의 범위는 유지한다. e2e 서버, Fleet/Agent 프로세스, 두 관제 자동 전환 드릴, 주 개발 테스트 티어는 이번 변경으로 자동 허용되지 않는다.

### 적용 순서와 검증

1. `deploy/docker-compose.review.yml`과 사용 설명을 주 클론에서 추가하고, `PROP-006` D4·D5 및 리뷰 클론의 `REVIEWER.md`·`AGENTS.override.md`를 동기화한다. 리뷰 클론의 추적 파일 변경은 기존 `review.py sync`로 받는다.
2. `docker compose -f deploy/docker-compose.review.yml config`와 `ps`에서 리뷰 프로젝트·포트·서비스 상태를 확인한다. 개발 프로젝트가 이미 돌고 있을 때 리뷰 프로젝트를 올리고 내린 뒤에도 개발 컨테이너·데이터가 그대로인지 확인한다.
3. 리뷰 클론에서 `TEST_DATABASE_URL=postgresql://…@127.0.0.1:15432/probe_solution_review_test`, `TEST_FLEET_DATABASE_URL=postgresql://…@127.0.0.1:15433/probe_fleet_review_test`, `PROBE_REQUIRE_DB=1`로 범위에 맞는 Solution·Fleet DB 스위트를 실행한다. 빈 DB의 마이그레이션과 두 번째 실행을 확인해 픽스처 정리가 재실행을 견디는지 검증한다.
4. 리뷰 요청에 동시성·승격·장애 시퀀스가 있으면 그 조건을 만드는 회귀 테스트를 별도로 작성·실행할 환경을 정한다. 두 독립 DB 호스트와 실제 Fleet/Solution 프로세스가 필요한 R11c·M5 드릴은 후속 확장으로 제안한다.

**완료 기준:** 리뷰 DB 스위트가 실제 DB에 연결해 통과하고, 리뷰 프로젝트 종료 후 개발 티어의 컨테이너·볼륨·데이터가 유지되며, Sage 보고서에서 DB 실행 근거와 미실행 드릴을 구분할 수 있다.

### 전달과 권한

현행 `review.py pull`은 `sage/reviews/`의 새 보고서만 주 클론으로 반입한다. 이 제안서는 `sage/proposals/`에 있으므로 그 명령으로 자동 전달되지 않는다. **이번 제안서는 Master가 파일을 확인해 주 클론에 반입**한다. 정기적인 Sage 제안서 왕복이 필요하다고 판단하면 `review.py`에 제안서 반입 규칙을 별도로 설계한다. 보고서 전용 커밋 규칙을 제안서 때문에 우회하지 않는다.

---

## 처리 결과

Master 처리 후 승인·수정·기각 사유와 실제 반영 파일·검증 결과를 기록한다.
