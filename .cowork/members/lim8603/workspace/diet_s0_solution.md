> TASK-262 S0 재집계(Forge #565 · develop `ef88bc37` · 분석 = 서브에이전트 Sonnet 읽기 전용 · Forge 검수 = TASK-262 §2A). 감사 원본 = `diet_audit_*.md`.

# TASK-262 S0 — Solution 남은 항목 재계수 (develop `ef88bc370` 기준 · 읽기 전용)

방법: 읽기 · grep · `git log de5bd7fc..HEAD`. 빌드 · 시험 · DB 는 돌리지 않았다. 줄 수는 읽고 센 추정치.

## 결론

- 12-12 뒤 `servers/solution` 에서 바뀐 것은 `4139c6ad9`(S1 S3 S6 S13 S14) · `f74d1cdf1`(리뷰 002 · 카운터) · `92e760db2`(#565 카운터) 뿐이다. 대상 항목의 파일 중 `fleet_client.rs` 만 건드렸고(S3 래퍼 삭제 −58줄), 나머지는 12-12 와 같다.
- **S11 은 이미 끝났다**(`4139c6ad9` 가 여섯 시험의 로컬 `send` 를 `common::send` 로 바꿨다). TASK-262 §2 에서 빼면 된다.
- 지움 6(S2 · S5 · S8 일부 · S9 · S12 · S15) · 결정 2(S4 · S10) · 이미 끝남 1(S11). 남김 판정은 S8 의 한 조각(링크 `direction` 거절)뿐.
- S10 은 감사의 전제가 틀렸다: 관제는 카탈로그의 `max_exposure_secs` 를 읽지 않는다(아래).

## 항목 표

| 번호 | 상태 | 파일:줄 (develop 머리) | 소비처 | 줄 수(코드/시험) | 권고 | 근거 |
|---|---|---|---|---|---|---|
| S2 + F11(Solution 쪽) | 있음 · 12-12 뒤 변경 없음 | `fleet_signal.rs:134-139`(경고 분기) · `:183-192` `hold_ticket`→`Option` · `:234` `take_signal(ticket: Option)` · `:242-287`(티켓 없는 행에 티켓 입히기 · `over()` `:316-320`) · `sw_update_installer.rs:241,314` `Owed.hold_ticket: Option` · `fleet_client.rs:869,913,955` `ticket: Option<Uuid>` · `ticket_envelope` | 관제는 언제나 티켓을 보낸다(`servers/fleet/src/bin/serve.rs:2086`). 시험: `tests/fleet_signal.rs:406-462`(두 시험 · 티켓 없는 `signal()`) · `tests/sw_update_install.rs:94`(티켓 없는 INSERT 도우미) · `:773-810`(`legacy` 시험). `generated*.ts` 영향 없음(proto 필드 그대로, 읽기만 필수로) | ~45 / ~65 | **지움** | 출시 전 호환 경로. 같은 업데이트 이중 설치를 막는 권고 잠금 · 티켓 기준 `OutcomeOwedAgain` 은 남는다(티켓 있는 경로). DB `hold_ticket` NULL 허용은 그대로(마이그레이션 손대지 않음). 관제 쪽 짝: `servers/fleet/src/serve.rs:3450-3462`(F11) 함께. |
| S5 + F16(Solution 쪽) | 있음 · 변경 없음 | `fleet_client.rs:493`(`envelope(Option)`) · `:515-545`(`Unimplemented` → `None`) · `:559` `SyncTarget::Ready.session: Option` · `:1532,1575` · `fleet_session.rs:11,42,65,140,148,163`(`Option<Uuid>` · `IS NOT DISTINCT FROM`) | 대역 플릿 `src/test_support/stand_in_fleet.rs:42-47,319,593`(`Sessions::Unknown`)(감사가 말한 `tests/test_support/` 가 아니라 `src/test_support/`) · 시험 1개 `tests/solution_overrides.rs:1097-1115` | ~30 / ~25 | **지움** | 배포된 옛 플릿 없음. `Unimplemented` 는 오류로 보고하면 된다. 관제 쪽 짝: `servers/fleet/src/serve.rs:3104-3117`(F16). 대역 플릿 파일은 감사 때 「카운터 작업 중」이라 범위 밖이었다; 카운터 커밋 `92e760db2` 이후 이 파일은 12-12 뒤 변경 없음(`git log` 비어 있음)이라 순서 제약은 풀린 것으로 보이나, Pulse 카운터 시험이 `Sessions` 를 쓰는지는 미확인(`tests/` 에서는 `solution_overrides.rs:1107` 한 곳뿐). |
| S8 | 있음 · 변경 없음 · **세 조각으로 가름** | (a) `overlays.rs:1045-1046` `pose` · `offset` 제거 + 주석 `:78,1024` (b) `:1104-1108,1174-1186` `{placement}-{P}` 포트 입양 + 시험 `:1706-1730` (c) `:671-678` 링크 `direction` 거절 | 콘솔: 유닛 포트 행은 `id: ${item.id}-${port.id}` 에 `equipment_port_id` 를 반드시 붙여 만든다(`client/src/features/layout/LayoutEditorView.tsx:479-481`). 입양은 `equipment_port_id` 가 비었고 id 가 그 이름인 행에만 걸린다 → 콘솔은 그런 행을 만들지 않는다. 콘솔 `overlayTypes.ts:479-485` 는 `direction` · `offset` 을 「읽어서 버리기만」 한다 | (a) ~3 (b) ~14 / ~25 (c) ~8 | (a) **지움** (b) **지움** (c) **남김** | (b) 콘솔 확인이 감사의 조건이었고 답이 나왔다: 입양될 행을 콘솔이 만들지 않는다(옛 초안 데이터뿐 · 출시 전). 새 행 id 짓는 `legacy_id` 줄은 이름만 바꿔 남긴다. (c) `direction` 을 조용히 무시하면 양방향 링크가 한 방향으로 줄어든다 = 조용한 오류 → 거절은 드러내는 처리라 남김. (a) 는 무해한 제거라 지워도 되고 효과가 3줄이라 (b) 와 함께 처리. |
| S9 | 있음 · 변경 없음 | `entities/solutions.rs:733-746` `reject_world_pack_hash` · 호출 `:643,:903` · 필드 `:218,:273`(`#[schema(ignore)]`) | `generated.ts` 의 `world_pack_hash`(`:2490,2740`)는 **응답** 스키마(`SheetSolution`/`Solution`)라 영향 없음(요청 스키마엔 이미 없음). 시험 `tests/lifecycle.rs:679-693` 두 호출 | ~20 / ~15 | **지움** | 요청 스키마에서 이미 빠진 필드를 「옛 클라이언트」용으로 거절. 지우면 serde 가 모르는 키를 무시. 거절 시험 둘도 삭제. 콘솔은 이 키를 보내지 않는다(`client/src` 는 읽기만). |
| S11 | **없음(이미 끝남)** | — | 여섯 시험 모두 `use common::{…, send}` 로 바뀜(`assignments.rs:15` · `delete_contracts.rs:27` · `equipment_types.rs:14` · `map_pin.rs:15` · `policy_save.rs:14` · `type_swap.rs:16`). `tests/common/mod.rs:1021` `pub async fn send` | 0 | **끝남 → §2 에서 뺀다** | 커밋 `4139c6ad9`(S1 · S3 · S6 · S13 · S14 와 한 커밋). 다른 시험의 로컬 `send`(`auth` · `list_contract` · `overlays` · `protocols` · `versions`)는 토큰 · `if_match` · 헤더 · etag 를 받는 다른 모양이라 S11 이 아니다. |
| S15 | 있음 · 변경 없음 | `agent_reporting.rs:362-364`(`restart_policy != Unspecified` 조건) · `:370-373`(`autostart` 가 `Some` 일 때만 비교) · 문서 `:335-336` · 시험 `tests/agent_reporting.rs:586-589` | 에이전트가 항상 보낸다(`servers/agent/src/control.rs:303` `autostart: Some(..)`). `RESEND_EVERY` 는 남긴다 | ~3 / ~4 | **지움** | 호환 봐주기. 없으면 어긋남으로 다시 보냄(드러나는 쪽). `other_id`(id 없음 = 어긋남)는 이미 어긋남으로 본다. 이득이 작아 S2 · S5 와 한 묶음으로. |
| S4 | 있음 · 변경 없음 | `solutions.rs:305-308` `SetProfile` · `:557` 라우트 · `:1732-1785` `set_profile` | **콘솔 호출 없음**(`client/src` 에 경로 없음 · `generated.ts` 에도 경로 없음). **새 소비처 1곳**: `deploy/drills/estop_latch_drill.py:120` 가 `PUT …/environment-profile` 을 부른다(감사에 없던 것). 시험 `tests/lifecycle.rs` · `solution_simulators.rs` · `authz_sweep.rs`. ADR-070 `:129` 가 이 경로를 서술한다 | ~60 / ~40 | **결정**(Master) | ADR-070 에 적힌 경로이고 TASK-180 Amendment 1 이 「서버 계약으로 남긴다」고 받아들인 결정이다. 지우면 생성 뒤 프로파일을 바꿀 길이 없어지고 드릴 스크립트도 고쳐야 한다. 지울 이유(콘솔 안 씀)와 남길 이유(ADR · 드릴 사용)가 둘 다 있어 결정. |
| S10 + F7 | 있음 · 변경 없음 | `fleet_client.rs:1253-1271` `payload_deadline_configs` · `:1484-1492` 두 스냅샷 · `:705` · `:1435-1437`(주석) · `fleet_drive.rs:43-96`(`PayloadConfig.max_exposure_secs`) · `proto/fleet.proto:417`(`payloads = 9`) · `:448`(`PayloadConfig.max_exposure_secs = 8`) | 관제 `serve.rs:2754-2761`(deadline 스냅샷 → `payload_deadlines`) · `fleet_core/intake.rs:82` | Solution ~35 / 관제 · proto 추가 | **결정**(관제 · proto 짝 · 아래 답) | 아래 「미확인 둘의 답」 참고. |
| S12 | 있음 · 변경 없음 | `entities/capabilities.rs:67-68`(object 를 검사 없이 통과) · 시험 `:148-151` · `fleet_client.rs:73`(`filter_map(as_str)` · 읽기 쪽) · 시험 `:1796-1800` | 쓰는 곳 없음(아래 「미확인 둘의 답」). 콘솔 `client/src/features/master/capabilityList.ts:46-57` `mergeCapabilities` 가 「원본의 비문자열 항목을 보존」한다(`EquipmentUnitCard.tsx:187` · `RobotInstancePanel.tsx:507` · `RobotsView.tsx:412`) | ~6 / ~8 | **지움**(object 는 422) | 만드는 곳이 저장소에 없다. 지운 뒤 서버가 object 를 거절하므로 콘솔의 보존 분기는 죽은 코드가 된다 → Lux 에 알림(`mergeCapabilities` · `asStringArray` 정리). 읽기 쪽 `filter_map(as_str)` 은 JSONB 방어라 남긴다. |
| F11 · F16 | S2 · S5 행에 합침 | — | — | — | — | Solution 쪽만 요청이라 위 두 행에 넣었다. 관제 쪽 줄(`serve.rs:3104-3117` · `:3450-3462` · 주석 `:203,215`)은 확인만 했고 세지 않았다. |

## 미확인 둘의 답

### S12 능력 object — 답: 쓰는 곳 없음 (지워도 됨, 조건 하나)

- 쓰기: `client/src` 의 모든 능력 저장이 문자열 배열 + 원본의 비문자열 보존(`mergeCapabilities`)이다. 새 object 를 **만드는** 콘솔 코드는 없다. 시더(`src/seed/bundle.rs:297`)는 문자열 `caps` 만, 베이스라인 마이그레이션의 `capabilities` 기본값은 모두 `'[]'` · `$j$[]$j$`(`0001_baseline.sql:4325~`; `'[]'::jsonb` 21곳). 서버 시험에서 object 를 넣는 것은 `capabilities.rs:149` 단위 시험과 `fleet_client.rs:1796-1800` 둘뿐.
- 읽기: 관제로 갈 때 `declared_capabilities`(`fleet_client.rs:63-77`)가 object 를 이미 **조용히 버린다**. 즉 object 항목은 지금도 아무 효과가 없다.
- 조건: 지우면 object 가 든 기존 행을 콘솔에서 저장할 때 422 가 난다(보존 분기가 그대로 보내므로). 출시 전 개발 DB 에 손으로 넣은 object 가 있을 때만 해당 — 실제 DB 는 확인하지 않았다(미확인).

### S10 적재물 기한 이중 스냅샷 — 답: 감사의 전제가 틀렸다. 관제는 카탈로그의 기한을 읽지 않는다

- 관제의 기한 값은 **`PayloadDeadlineSet` 하나**만 쓴다: `serve.rs:2754-2761` → `payloads_from_configs`(`:3427-3445`) → `payload_deadlines` → `fleet_core/intake.rs:82` 가 `max_exposure_secs(payload_type)` 로 마감을 찍는다.
- 카탈로그 `PayloadConfig.max_exposure_secs`(proto field 8)는 `fleet_drive.rs:93` 가 채우지만, 관제 · core · robot 어디에서도 읽는 곳이 없다(`rg max_exposure` — `servers/fleet/src` 는 위 deadline 경로와 시험(`serve.rs:8879`)뿐, `core` · `servers/robot` 0건). 즉 **죽은 쪽은 카탈로그의 field 8** 이고 deadline 스냅샷이 아니다.
- 범위도 다르다: deadline 스냅샷은 마스터 데이터의 **모든** 적재물 종류(`SELECT … FROM payloads`), 카탈로그는 그 solution 이 선언한 종류만(`fleet_drive.rs:43-50` `payload_ids @>`). 선언하지 않은 종류의 오더도 지금은 기한이 찍힌다. 감사 권고(「플릿이 카탈로그에서 기한을 읽게 바꾼 뒤 `PayloadDeadlineSet` 은퇴」)대로 하면 선언 안 한 종류의 기한이 사라질 수 있다 — 동작 변화다.
- 따라서 두 길이 있다. (가) 카탈로그의 field 8 을 `reserved` 로 지움(Solution `fleet_drive.rs` 2줄 + proto + 관제 시험, 동작 불변) — 가장 싸다. (나) 감사 권고(관제를 카탈로그로 옮기고 deadline 스냅샷 은퇴) — 범위 의미가 바뀌고 관제 · proto 를 건드린다.
- 권고: 「결정」으로 두되 (가)를 추천(동작 불변 · 계약 정리). `fleet_client.rs:1435` 주석의 「카탈로그 이전 플릿」이라는 이유는 사실과 맞지 않으니 (가) 를 택하면 주석 · 이중 스냅샷 설명도 고친다. 이유: 두 스냅샷이 둘 다 필요한 것은 호환 때문이 아니라 범위가 달라서다.

## 확인하지 못한 것 · 한계

- 빌드 · 시험 · DB 미실행. S2 · S5 의 줄 수는 읽고 센 추정이다.
- S12: 실제 개발 · 현장 DB 에 object 능력이 있는지 미확인(저장소 안 생산자 없음까지만 확인).
- S5: Pulse 카운터 시험(`tests/robot_counters*.rs`)이 `stand_in_fleet` 의 `Sessions` 를 쓰는지 확인하지 못했다(`grep Sessions::` 은 `solution_overrides.rs:1107` 한 곳).
- S8(b): 콘솔이 만드는 행만 확인했다. 저장된 옛 초안 · 시더 레이아웃 데이터에 입양 대상 행이 있는지는 미확인(시더 `src/seed` 에서 `{placement}-` 모양 검색은 0건).
- S4: 드릴 스크립트 외 다른 배포 스크립트 · 문서(`deploy/`)가 이 경로를 쓰는지는 `rg environment-profile deploy servers tests` 로만 보았다(드릴 한 곳 + ADR-070 · TASK-180 · MS-003 문서).
- 관제 쪽 짝(F11 · F16 · F7)은 줄 위치만 확인했고 따로 세지 않았다.
