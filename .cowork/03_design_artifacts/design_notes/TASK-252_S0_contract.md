# TASK-252 S0 — 정책을 솔루션에 닫는 계약 (설계 안)

> 상태: **안(#472 · 메인)** — 구현 전. 근거 = [TASK-252](../../04_implementation/tasks/TASK-252.md) · Master #472 「옵션 관련이 마무리돼야 솔루션으로 패킹된 닫힌 데이터를 모을 수 있다」 → 기준선 판(TASK-220 S4) 앞에 둠. 콘솔 폼(S1 · Lux)은 이 계약을 읽는다.

## 1. 목표 한 줄

판 하나가 **솔루션 버전 + 관제가 적용한 정책 값**으로 다시 만들어진다. 동작을 바꾸는 값은 정책(솔루션) · 관제 설정 · 배포 값 셋 가운데 한 곳에만 있고, 판 시작 때 셋 모두 판 기록에 남는다.

## 2. 지금 (#472 조사)

| 자리 | 무엇 | 문제 |
|---|---|---|
| 관제 `site_policy.rs` | `SitePolicy` · serde 어휘 · 기본값(아홉 옵션) | Solution 이 모른다 → 오타 · 어휘 밖 값은 인계(InitFleet) 거절 때에야 드러남 · 알 수 없는 키는 조용히 무시(`charge.low_soc` 포함) |
| 관제 상수 | `DEFAULT_LOW_SOC` 0.3 · `DEFAULT_TARGET_SOC` 0.9(`fleet_core.rs` 93 · 97) · 충전 조기 종료 셋 | #468 판정 = 솔루션 정책인데 코드 상수 |
| 관제 환경변수 | `FLEET_STOP_UNSTARTED`(정상 정지 때 시작 안 한 작업) · `FLEET_RESTART_QUARANTINE`(재시작 부팅 격리) | 동작 스위치인데 배포 값 |
| 관제 환경변수(배포 조율) | `FLEET_ROUTE_BY`(기본 `time` · 판 도구가 같은 값을 다시 줌) · `FLEET_BUSY_*` · `FLEET_PIVOT_*` · `FLEET_STEER_*` | 운영자 옵션은 아님(TASK-252 §2 밖) · 판 기록에 안 남음 |
| 시드 | `bundle.json` 에 `policy_json` 없음 | 모든 판이 코드 기본값 |
| OpenAPI | `policy_json` = 스키마 없는 `{}` | 콘솔이 폼을 만들 근거가 없음 |

## 3. 안

1. **정본 = `probe-fleet-interface`**(Solution · 관제가 이미 함께 의존하는 계약 크레이트)로 `SitePolicy` 어휘와 기본값을 옮긴다. `EvidenceGrade` 도 함께. 관제 `site_policy.rs` 는 그 타입을 다시 내보내기만 한다.
2. **알 수 없는 키 = 작성할 때 거절 · 인계할 때는 받되 알림**. 원래 결정(`site_policy.rs` 모듈 문서 「다른 소비자가 문서를 키워도 관제가 거절하지 않는다」)의 뜻 = 버전이 어긋난 소비자 사이에서 인계가 깨지지 않게 · 지금 소비자는 관제와 Solution(`labels_name_ports` 가 `order_targets` 를 읽음) 둘이고 둘 다 정본 어휘를 쓴다. 빈틈은 「오타 · 옛 키가 조용히 묻힘」(`charge.low_soc` 처럼 운영자가 바꿨다고 믿는 값이 먹지 않음 = 무언 결함) → ① Solution 저장 · 승격 = 정본 어휘 밖 키 거절(400 · 어느 키인지 말함 · 옛 솔루션은 승격 게이트 경고) ② 관제 인계 = 지금처럼 받되 무시한 키를 로그 + Warning 알람으로 남김(버전 어긋남은 받는다 · 조용히 묻지는 않는다).
3. **Solution 저장 검사**: 초안 정책 저장 · 승격 때 같은 파서로 검사 → 어휘 밖 · 알 수 없는 키 = 400.
4. **OpenAPI 스키마**: `SitePolicy` 에 `utoipa::ToSchema`(키 · 어휘 · 기본값 · 한 줄 설명) → Solution `policy_json` 스키마 → `npm run gen:api`.
5. **옮기는 값**(층 판정 #468 승인대로):
   - 정책으로: `charge.low_soc` · `charge.target_soc`(지금 상수 0.3 · 0.9 = 기본값 그대로) · 충전 조기 종료 셋 · `stop.unstarted`(`FLEET_STOP_UNSTARTED`) · `restart.quarantine`(`FLEET_RESTART_QUARANTINE`). 환경변수는 한 판 동안 「정책에 없을 때의 기본값」으로만 읽고 경고 → 다음 판에 걷음.
   - 관제 설정으로: aging(TASK-215 S3 · 코드가 생길 때).
   - 배포 값으로 남김: `FLEET_ROUTE_BY` · `FLEET_BUSY_*` · `FLEET_*_TURN_*`(경로 비용 조율 · 운영자 옵션 아님). 판 도구는 기본값과 같은 `FLEET_ROUTE_BY=time` 을 더 주지 않는다.
6. **관제 적용 값 REST**: `GET /policy/applied` = 기본값을 채운 정책 + 출처(솔루션 버전 · 인계 시각) + 배포 조율 값(경로 비용 · 혼잡 가중 · 회전 비용)의 지금 값 → `gen:api:fleet`.
7. **시드**: 생성기가 시드 솔루션에 `policy_json`(기본값을 명시)을 쓴다 → 판마다 정책이 솔루션 안에 있다.
8. **판 매니페스트**(TASK-220 S4 ①): 판 시작 때 `GET /policy/applied` + 솔루션 버전 + 빌드 종류 · 커밋 + 시뮬 파일 해시를 판 폴더에 → 판 기록표의 「조건」은 이 파일을 가리킨다.

## 3A. 착수 때 다듬은 것 (#475 · 메인 · AI 범위 · 보고)

- **조기 종료 셋 = 지금은 하나만.** 셋(TASK-215 §충전 조기 종료) = ① 우선순위로 조기 종료 켜기 · 끄기 ② 일으키는 우선순위 ③ 조기 종료 최소 충전량. ① ② 는 TASK-215 S13(우선순위 배정 S1 뒤)가 만들 옵션이라 코드가 없다 → S13 가 이 스키마에 더한다(콘솔 몫 포함). ③ 은 S4a 의 `WORK_FROM_CHARGE_SOC` 0.8(일할 로봇이 없을 때 충전 중 로봇을 풀어 줄 최소 충전량)이 이미 그 값이다 → `charge.release_for_work_soc`(기본 0.8).
- **재시작 격리는 인계 전에 판단한다.** 격리(`quarantine_at_boot`)는 기동 때 원장 복원 안에서 정해지고 그때는 솔루션 정책이 아직 없다 → 관제가 인계 때 적용한 정책 문서를 원장(관제 실행 기록)에 남기고, 다음 기동은 그 값의 `restart.quarantine` 으로 판단한다. 기록이 없으면(첫 기동 · 옛 원장) 기본 켬. 환경변수는 한 판 동안 「정책 기록에 키가 없을 때의 값」 + 경고.
- **키 이름**: `charge.low_soc` · `charge.target_soc` · `charge.release_for_work_soc`(0 – 1 · `low_soc < target_soc`) · `stop.unstarted`(`cancel` · `hold` · 기본 `cancel`) · `restart.quarantine`(`on` · `off` · 기본 `on`). 값 범위 밖 = 어휘 밖과 같이 거절.
- **알 수 없는 키 목록 = 한 곳**: 엄격 읽기는 문서 구조체의 `deny_unknown_fields` 로 · 관대 읽기는 같은 구조체로 읽되 먼저 알려진 키 표에 없는 경로를 걷어 내고 그 경로 목록을 돌려준다. 표와 구조체가 어긋나면 「모든 키를 채운 문서가 엄격 읽기를 통과한다」 시험이 잡는다.
- **무시한 키 알람** = 관제 Warning `fleet_policy_keys_ignored`(인계마다 다시 판정 · 다음 인계에 없으면 내려감) · 콘솔 번역 = Lux(로캘 · 알람 카탈로그).
- **구현 순서(한 조각 안의 단계)**: ① 계약 크레이트 `policy` 모듈(어휘 · 기본값 · 엄격 / 관대 읽기 · `openapi` 선택 기능) ② 관제가 새 키를 씀(문턱 · 최소 충전량 · 정지 · 격리 기록) + 무시한 키 알람 ③ Solution 저장 · 승격 검사 + OpenAPI 스키마 + `gen:api` ④ 관제 `GET /policy/applied` + `gen:api:fleet` ⑤ 시드 `policy_json` · 판 매니페스트 · `interface_contract.md`.

## 4. 시험 (고치기 전 빨강 먼저)

- 파서: 엄격 읽기(작성용)는 알 수 없는 키 거절(지금은 통과 = 빨강) · 관대 읽기(인계용)는 받고 무시한 키 목록을 냄 · 옮긴 다섯 키의 기본값 · 어휘 밖 값.
- Solution: 어휘 밖 · 알 수 없는 키 저장 = 400 · 승격 게이트 경고(옛 솔루션).
- 관제: 정책의 `charge.low_soc` 가 충전 판단에 먹는다(지금은 무시 = 빨강) · `stop.unstarted` · `restart.quarantine` 이 환경변수 없이 정책으로 · 환경변수만 있으면 경고 + 그 값.
- REST: `/policy/applied` 가 인계받은 정책과 같다(e2e = S2).

## 5. 결정이 필요한 것

없음(AI 범위로 봄 · 보고): 층 판정은 #468 승인 · 알 수 없는 키는 작성 때 거절 · 인계 때 알림(원래 결정의 버전 어긋남 허용을 지키며 무언 결함을 막음) · 정본 자리는 기존 계약 크레이트 · OpenAPI 스키마 도출은 계약 크레이트의 선택 기능(`openapi` · 로봇 쪽 빌드에 utoipa 를 끌어오지 않게).
