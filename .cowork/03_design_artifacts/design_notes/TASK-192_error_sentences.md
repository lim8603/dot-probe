# TASK-192 — 코드를 붙이지 않은 오류 사유

오류 사유에 코드를 붙이는 기준 = **화면을 바르게 써도 만나는가**(상태나 다른 데이터 때문의 거절 · 로그인 · 권한 · 파일 반입 · 서버 설정 없음). 화면의 입력 칸이 먼저 막거나 화면이 만들 수 없는 요청은 개발자가 읽는 영문 문장만 둔다. 코드가 있는 사유의 목록은 코드가 정본이다 — `servers/solution/src/message_codes.rs` · `servers/fleet/src/message_codes.rs` · `servers/order-sim/src/message_codes.rs`(OpenAPI `MessageCode`).

줄 번호는 #595 판정 때(`50b878e89`)의 것이다.

## Solution

| 자리 | 문장 | 까닭 |
|---|---|---|
| auth.rs:258 | (format!("invalid token: {e}")) | 토큰 · 헤더의 모양: 화면은 401 에 세션 갱신 · 로그아웃으로 답하고 문장을 내지 않는다 |
| auth.rs:261 | ("wrong token type".to_owned()) | 토큰 · 헤더의 모양: 화면은 401 에 세션 갱신 · 로그아웃으로 답하고 문장을 내지 않는다 |
| auth.rs:287 | ("missing Authorization header".to_owned()) | 토큰 · 헤더의 모양: 화면은 401 에 세션 갱신 · 로그아웃으로 답하고 문장을 내지 않는다 |
| auth.rs:290 | ("expected Bearer token".to_owned()) | 토큰 · 헤더의 모양: 화면은 401 에 세션 갱신 · 로그아웃으로 답하고 문장을 내지 않는다 |
| auth.rs:583 | ("missing authenticated user".to_owned()) | 토큰 · 헤더의 모양: 화면은 401 에 세션 갱신 · 로그아웃으로 답하고 문장을 내지 않는다 |
| auth.rs:606 | ("missing authenticated user".to_owned()) | 토큰 · 헤더의 모양: 화면은 401 에 세션 갱신 · 로그아웃으로 답하고 문장을 내지 않는다 |
| auth.rs:627 | ("missing authenticated user".to_owned()) | 토큰 · 헤더의 모양: 화면은 401 에 세션 갱신 · 로그아웃으로 답하고 문장을 내지 않는다 |
| auth.rs:739 | (format!( "language must be one of {}", LANGUAGES.join(" / ") )) | 화면의 언어 목록만 보낸다 |
| page.rs:82 | (format!("invalid {key}: {v}")) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:98 | (format!( "invalid sort direction: {other} (expected asc\|desc)" )) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:172 | (format!( "unknown filter field: {SEEDED_NAMES_KEY}" )) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:177 | (format!( "filter[{SEEDED_NAMES_KEY}] widens filter[name] and is not given without it" )) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:182 | (format!( "filter[{SEEDED_NAMES_KEY}] must be a JSON array of names: {raw}" )) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:220 | (format!("invalid uuid for filter[{key}]: {value}")) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:230 | (format!( "invalid bool for filter[{key}]: {value}" )) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:253 | (format!("unknown filter field: {key}")) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:272 | (format!("unknown sort field: {field}")) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:356 | (format!("page out of range: {}", params.page)) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| page.rs:444 | ("unreadable If-Match header".to_owned()) | 목록 질의(정렬 · 필터 · 쪽 번호 · If-Match)는 화면이 만든다 |
| solution_fleets.rs:76 | ( "fleet_backup_sw_instance_id needs fleet_sw_instance_id — redundancy has a main and a backup" .to_owned(), ) | 관제 선택 칸이 백업만 고르거나 같은 설치본을 두 번 고른 저장을 먼저 막는다 |
| solution_fleets.rs:81 | ( "the backup fleet install must differ from the main".to_owned(), ) | 관제 선택 칸이 백업만 고르거나 같은 설치본을 두 번 고른 저장을 먼저 막는다 |
| sw_update_installer.rs:585 | (reason) | REST 응답이 아니다: 배경 설치기가 실패 사유로 기록한다 |
| entities/agent_discovery.rs:752 | (format!( "host_kind must be one of {}", crate::entities::sw_instances::HOST_KINDS.join(" / ") )) | 종류와 대상 선택 칸이 함께 움직인다 |
| entities/agent_discovery.rs:759 | ( "robot_instance_id requires host_kind = Robot".to_owned(), ) | 종류와 대상 선택 칸이 함께 움직인다 |
| entities/agent_discovery.rs:764 | ( "equipment_id requires host_kind = Equipment".to_owned(), ) | 종류와 대상 선택 칸이 함께 움직인다 |
| entities/batch.rs:54 | ( "serial_prefix must not be empty (and no default prefix is set)".to_owned(), ) | 일괄 추가 창이 접두어 · 개수를 먼저 검사한다 |
| entities/batch.rs:59 | (format!( "count must be between 1 and {MAX_BATCH}" )) | 일괄 추가 창이 접두어 · 개수를 먼저 검사한다 |
| entities/capabilities.rs:64 | ("capabilities must be an array".to_owned()) | 카탈로그에서 고르는 칸이라 화면이 만들 수 없다 |
| entities/capabilities.rs:68 | (format!( "capabilities must be an array of strings (entry {index} is not a string)" )) | 카탈로그에서 고르는 칸이라 화면이 만들 수 없다 |
| entities/capabilities.rs:75 | (known_or_vendor_message(id, subject)) | 카탈로그에서 고르는 칸이라 화면이 만들 수 없다 |
| entities/drive_limits.rs:29 | (format!("{field}: {e}")) | 화면이 같은 커널 규칙으로 저장 전에 검사한다(driveLimits.ts) |
| entities/drive_limits.rs:32 | (e.to_string()) | 화면이 같은 커널 규칙으로 저장 전에 검사한다(driveLimits.ts) |
| entities/drive_limits.rs:34 | (format!("{field}: {e}")) | 화면이 같은 커널 규칙으로 저장 전에 검사한다(driveLimits.ts) |
| entities/drive_limits.rs:44 | (format!("{field}: {e}")) | 화면이 같은 커널 규칙으로 저장 전에 검사한다(driveLimits.ts) |
| entities/drive_limits.rs:45 | (e.to_string()) | 화면이 같은 커널 규칙으로 저장 전에 검사한다(driveLimits.ts) |
| entities/drive_limits.rs:47 | (format!("{field}: {e}")) | 화면이 같은 커널 규칙으로 저장 전에 검사한다(driveLimits.ts) |
| entities/equipment_types.rs:110 | ("kind must not be empty".to_owned()) | 종류 편집 폼(zod)과 셀 편집기가 먼저 막거나 만들 수 없다 |
| entities/equipment_types.rs:113 | ( "spec must be a JSON object".to_owned(), ) | 종류 편집 폼(zod)과 셀 편집기가 먼저 막거나 만들 수 없다 |
| entities/equipment_types.rs:121 | (format!( "ports: cell '{}' names payloads — only a robot slot does", cell.id )) | 종류 편집 폼(zod)과 셀 편집기가 먼저 막거나 만들 수 없다 |
| entities/equipment_types.rs:132 | (format!("{name} must be positive")) | 종류 편집 폼(zod)과 셀 편집기가 먼저 막거나 만들 수 없다 |
| entities/equipments.rs:273 | (format!( "ports follow the type — a unit edits its ports, not their number; expected keys [{}], got [{}]", expected.join(", "), got.join(", ") )) | 포트 키는 종류를 따라가고 방향은 선택 칸, 통신 ID 빈 값은 null 로 보낸다 |
| entities/equipments.rs:352 | (format!( "ports[{i}].id must be a non-empty string" )) | 포트 키는 종류를 따라가고 방향은 선택 칸, 통신 ID 빈 값은 null 로 보낸다 |
| entities/equipments.rs:357 | (format!( "ports[{i}].id `{id}` is used more than once" )) | 포트 키는 종류를 따라가고 방향은 선택 칸, 통신 ID 빈 값은 null 로 보낸다 |
| entities/equipments.rs:363 | (format!( "ports[{i}].comm_id must be a non-empty string or absent" )) | 포트 키는 종류를 따라가고 방향은 선택 칸, 통신 ID 빈 값은 null 로 보낸다 |
| entities/equipments.rs:386 | (format!( "ports[{i}].direction must be one of {PORT_DIRECTIONS:?}" )) | 포트 키는 종류를 따라가고 방향은 선택 칸, 통신 ID 빈 값은 null 로 보낸다 |
| entities/equipments.rs:399 | (format!( "ports[{i}].direct_comm.timeout_overrides[{stage}] must be at least 1 second" )) | 타임아웃 · 일시정지 칸이 1 미만을 버린다 |
| entities/equipments.rs:410 | (format!( "ports[{i}].direct_comm.pause_limit_s must be at least 1 second" )) | 타임아웃 · 일시정지 칸이 1 미만을 버린다 |
| entities/equipments.rs:506 | ("unknown type_id".to_owned()) | 종류는 목록에서 고른다 |
| entities/equipments.rs:715 | ("unknown type_id".to_owned()) | 종류는 목록에서 고른다 |
| entities/fleet_pairs.rs:233 | ( "name, main_host and backup_host are required".to_owned(), ) | 추가 · DB 저장 칸이 먼저 막는다(addReady · sameHosts · urlOk) |
| entities/fleet_pairs.rs:238 | ( "a pair needs two different hosts".to_owned(), ) | 추가 · DB 저장 칸이 먼저 막는다(addReady · sameHosts · urlOk) |
| entities/fleet_pairs.rs:292 | (format!( "the {host} host's database URL must start with postgres:// or postgresql://" )) | 추가 · DB 저장 칸이 먼저 막는다(addReady · sameHosts · urlOk) |
| entities/host_clocks.rs:156 | (format!( "mode must be one of {}", CLOCK_MANAGEMENT.join(" / ") )) | 선택 칸 |
| entities/job_templates.rs:146 | ("mission_skeleton must be an array".to_owned()) | 단계 편집기와 파일 검사(jobTemplateMeta)가 저장 · 반입 전에 막는다 |
| entities/job_templates.rs:150 | (format!("step {i} must be an object")) | 단계 편집기와 파일 검사(jobTemplateMeta)가 저장 · 반입 전에 막는다 |
| entities/job_templates.rs:155 | (format!( "step {i} (Primitive) action must be one of {}", PRIMITIVE_ACTIONS.join(" \| ") )) | 단계 편집기와 파일 검사(jobTemplateMeta)가 저장 · 반입 전에 막는다 |
| entities/job_templates.rs:162 | (format!( "step {i} (Primitive) requires a target" )) | 단계 편집기와 파일 검사(jobTemplateMeta)가 저장 · 반입 전에 막는다 |
| entities/job_templates.rs:170 | (format!( "step {i} (PackRef) requires a valid pack_id" )) | 단계 편집기와 파일 검사(jobTemplateMeta)가 저장 · 반입 전에 막는다 |
| entities/job_templates.rs:176 | (format!( "step {i} has an unknown kind (expected Primitive \| PackRef)" )) | 단계 편집기와 파일 검사(jobTemplateMeta)가 저장 · 반입 전에 막는다 |
| entities/job_templates.rs:186 | (format!( "step {i} target has an empty {{}} placeholder" )) | 단계 편집기와 파일 검사(jobTemplateMeta)가 저장 · 반입 전에 막는다 |
| entities/map_versions.rs:360 | ("missing file field".to_owned()) | multipart · CRS 모양: 업로드 창이 파일 · 축척 · 원점을 먼저 검사한다 |
| entities/map_versions.rs:521 | )?; let staged = staging_path(&state, body.import_id);  | multipart · CRS 모양: 업로드 창이 파일 · 축척 · 원점을 먼저 검사한다 |
| entities/map_versions.rs:568 | )?; let (source, prepared) = prepare_vector(&body.source | multipart · CRS 모양: 업로드 창이 파일 · 축척 · 원점을 먼저 검사한다 |
| entities/map_versions.rs:604 | ( "width_m and height_m must be positive finite metres".to_owned(), ) | 빈 배경 추가 창이 양수를 먼저 검사한다 |
| entities/map_versions.rs:647 | )?; let path = FsPath::new(&version.storage_path).join(s | multipart · CRS 모양: 업로드 창이 파일 · 축척 · 원점을 먼저 검사한다 |
| entities/map_versions.rs:1572 | ( "no geometry left after layer mapping — at least one layer must be structure or drawing" .to_owned(), ) | 가져오기 마법사 · 배경 편집기가 만들 수 없는 요청(마지막 레이어 삭제 · 이름 칸 · 발행 버튼 잠김) |
| entities/map_versions.rs:1631 | ( "a raster background has no layers to classify — send an empty layer_mapping" .to_owned(), ) | 가져오기 마법사 · 배경 편집기가 만들 수 없는 요청(마지막 레이어 삭제 · 이름 칸 · 발행 버튼 잠김) |
| entities/map_versions.rs:1652 | ( "a vector source needs at least one layer".to_owned(), ) | 가져오기 마법사 · 배경 편집기가 만들 수 없는 요청(마지막 레이어 삭제 · 이름 칸 · 발행 버튼 잠김) |
| entities/map_versions.rs:1662 | ( "layer names must not be empty".to_owned(), ) | 가져오기 마법사 · 배경 편집기가 만들 수 없는 요청(마지막 레이어 삭제 · 이름 칸 · 발행 버튼 잠김) |
| entities/map_versions.rs:1667 | (format!("duplicate layer '{name}'")) | 가져오기 마법사 · 배경 편집기가 만들 수 없는 요청(마지막 레이어 삭제 · 이름 칸 · 발행 버튼 잠김) |
| entities/map_versions.rs:1682 | (format!( "segment refers to layer index {} but there are {layer_count} layers", segment.layer )) | 가져오기 마법사 · 배경 편집기가 만들 수 없는 요청(마지막 레이어 삭제 · 이름 칸 · 발행 버튼 잠김) |
| entities/map_versions.rs:1691 | ( "segment coordinates must be finite numbers".to_owned(), ) | 가져오기 마법사 · 배경 편집기가 만들 수 없는 요청(마지막 레이어 삭제 · 이름 칸 · 발행 버튼 잠김) |
| entities/map_versions.rs:1740 | (format!( "unknown layer '{}' in layer_mapping", assignment.layer )) | 가져오기 마법사 · 배경 편집기가 만들 수 없는 요청(마지막 레이어 삭제 · 이름 칸 · 발행 버튼 잠김) |
| entities/map_versions.rs:1866 | (format!("invalid multipart upload: {err}")) | multipart · CRS 모양: 업로드 창이 파일 · 축척 · 원점을 먼저 검사한다 |
| entities/mod.rs:61 | (format!("{path} must be an object")) | pose · 셀 배열의 모양: 편집기가 만들 수 없다 |
| entities/mod.rs:64 | (format!( "{path}.{field} must be a number" )) | pose · 셀 배열의 모양: 편집기가 만들 수 없다 |
| entities/mod.rs:119 | (format!("{field}: {err}")) | pose · 셀 배열의 모양: 편집기가 만들 수 없다 |
| entities/mod.rs:122 | (format!("{field}: {err}")) | pose · 셀 배열의 모양: 편집기가 만들 수 없다 |
| entities/organizations.rs:168 | (format!( "state must be one of {}", ORG_STATES.join(" / ") )) | 선택 칸 |
| entities/overlays.rs:255 | ("overlay data must be an object".to_owned()) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:443 | (format!("`{key}` must be an array")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:455 | (format!("{ctx} must be an object")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:460 | (format!("{ctx}.id must be a non-empty string")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:462 | (format!( "duplicate id `{id}` in {ctx}" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:479 | (format!( "{ctx} must be a positive number of metres" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:488 | (format!( "{ctx}.enabled must be a boolean" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:529 | (format!("zone[{i}] must be an object")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:536 | (format!("zone[{i}].id must be a non-empty string")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:539 | (format!("duplicate zone id `{id}`")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:547 | (format!("zone[{i}].taxonomy must be a string")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:549 | (format!( "zone[{i}].taxonomy `{taxonomy}` is not one of {ZONE_TAXONOMY:?}" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:568 | (format!("zone[{i}].polygon must be an array")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:570 | (format!( "zone[{i}].polygon needs at least {MIN_POLYGON_VERTICES} vertices, got {}", polygon.len() )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:580 | (format!( "zone[{i}].polygon[{v}] must be a [x, y] number pair" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:596 | (format!("{ctx} must be an array of model ids")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:602 | (format!("{ctx} must hold model ids (UUIDs)")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:604 | (format!("{ctx} names `{id}` twice")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:625 | (format!( "{ctx}.service_point must be a boolean" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:640 | (format!( "{ctx}.constraints must be an array of strings" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:668 | (format!("{ctx}.{endpoint} must be a non-empty string")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:671 | (format!( "{ctx}.{endpoint} references unknown node `{node}`" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:681 | (format!( "{ctx}.direction is retired — a link goes from → to only; draw the way back as its own link" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:691 | (format!("{ctx}.drive: {e}")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:693 | (format!( "{ctx}.drive.orientation must be a finite number of radians" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:710 | (format!( "{ctx}.{field} must be a non-negative number" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:732 | (format!("{ctx}.trajectory: {why}")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:821 | (format!( "{ctx}.node_id references unknown node `{node}`" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:827 | (format!( "{ctx}.node_id must be a non-empty string or null" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:838 | (format!("{ctx}.level must be integer")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:850 | (format!( "{ctx}.direction must be one of In \| Out \| Both" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:862 | (format!( "{ctx}.equip_id `{equip}` is not an equipment placement in this overlay" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:868 | (format!( "{ctx}.equip_id must be an equipment placement id string" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:905 | (format!( "{ctx}.comm_id must be a non-empty string of at most {} bytes, or null", super::equipments::COMM_ID_MAX_BYTES )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:919 | (format!( "{ctx}.equipment_port_id needs equip_id — the placement that carries the unit" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:925 | (format!( "{ctx}.equipment_port_id must be a non-empty string or null" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:952 | (format!("{ctx}.equipment_id must be a UUID")) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:955 | (format!( "{ctx}.equipment_id `{id}` is placed twice — one unit stands in one place" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:966 | (format!( "{ctx} needs `equipment_id` (registered unit) or a non-empty `equipment_type`" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:972 | (format!( "{ctx}.equipment_id must be a UUID string" )) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/overlays.rs:1205 | (reason) | 구조 검증: 편집기가 만들 수 없는 모양(게이트에서는 reason 영문) |
| entities/payload_instances.rs:132 | ("unknown payload_id".to_owned()) | 운반물은 목록에서 고른다 |
| entities/payload_instances.rs:186 | ("unknown payload_id".to_owned()) | 운반물은 목록에서 고른다 |
| entities/payload_tags.rs:81 | ("name must not be blank".to_owned()) | 폼이 이름 · 마찰 계수를 먼저 검사한다 |
| entities/payload_tags.rs:84 | ( "friction must be a number above zero".to_owned(), ) | 폼이 이름 · 마찰 계수를 먼저 검사한다 |
| entities/payloads.rs:192 | (format!("{name} must be positive")) | 치수 칸이 0 을 받지 않는다 |
| entities/promotion_gates.rs:92 | ( "force_reason is required when force_approved is true".to_owned(), ) | 게이트 화면이 사유 없이는 강제 승인을 못 누르고 검사 키는 카탈로그다 |
| entities/promotion_gates.rs:147 | (format!("unknown gate check: {}", c.key)) | 게이트 화면이 사유 없이는 강제 승인을 못 누르고 검사 키는 카탈로그다 |
| entities/protocols.rs:221 | (message.into()) | 헬퍼: B 문장은 아래 validation() 행에 있다 |
| entities/reference_sheet.rs:156 | (format!( "format `{other}` is not one of json, csv, xlsx" )) | 형식은 버튼이 고른다 |
| entities/robot_instances.rs:110 | ( "serial_number must not be empty".to_owned(), ) | 폼이 시리얼 · 부품을 요구하고 모델은 목록에서 고른다 |
| entities/robot_instances.rs:189 | ("part is required".to_owned()) | 폼이 시리얼 · 부품을 요구하고 모델은 목록에서 고른다 |
| entities/robot_instances.rs:306 | ( "request_id was already used for another counters write".to_owned(), ) | 요청 ID 는 화면이 만드는 UUID |
| entities/robot_instances.rs:583 | ( "request_id was already used for another counters write".to_owned(), ) | 요청 ID 는 화면이 만드는 UUID |
| entities/robot_instances.rs:593 | ( "request_id was already used for another counters write".to_owned(), ) | 요청 ID 는 화면이 만드는 UUID |
| entities/robot_instances.rs:809 | ("unknown model_id".to_owned()) | 폼이 시리얼 · 부품을 요구하고 모델은 목록에서 고른다 |
| entities/robot_instances.rs:899 | ("unknown model_id".to_owned()) | 폼이 시리얼 · 부품을 요구하고 모델은 목록에서 고른다 |
| entities/robot_models.rs:346 | ( "field_side_margin_mm must be 0 to 1000".to_owned(), ) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:354 | ( "field_front_margin_mm must be 0 to 5000".to_owned(), ) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:363 | (format!( "robot_kind must be one of {}", ROBOT_KINDS.join(", ") )) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:377 | ( "drive is not a fixed robot's property — leave it unset".to_owned(), ) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:382 | (format!( "drive `{drive}` is not one of {} for a {} robot", allowed.join(", "), body.robot_kind )) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:401 | (format!("{name} must be positive")) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:409 | ( "heading_deviation_deg must be from 1 to 180".to_owned(), ) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:417 | ( "max_payload_kg must be a non-negative number".to_owned(), ) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:425 | (format!( "payload_slots declares {} slots but multi_load is off", slots.count() )) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:446 | (format!("{name} must be positive")) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:453 | ( "stability_margin must be above zero and at most 1".to_owned(), ) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/robot_models.rs:458 | ( "deck_height_mm must not be negative".to_owned(), ) | 모델 폼(zod) · 셀 편집기 · 선택 칸이 먼저 막는다 |
| entities/settings.rs:144 | ("value must be a non-empty string".to_owned()) | 설정 화면 · 시간 설정 칸이 먼저 막는다 |
| entities/settings.rs:156 | (message) | 서버 이름 길이는 설정 화면이 먼저 막는다(접두어만 A) |
| entities/settings.rs:166 | ("value must be a number between 0 and 1".to_owned()) | 설정 화면 · 시간 설정 칸이 먼저 막는다 |
| entities/settings.rs:175 | (format!( "value must be whole milliseconds between 1 and {MAX_MILLIS}" )) | 설정 화면 · 시간 설정 칸이 먼저 막는다 |
| entities/settings.rs:186 | (format!("value must be one of {}", words.join(" / "))) | 설정 화면 · 시간 설정 칸이 먼저 막는다 |
| entities/settings.rs:192 | (format!( "value must be a list of at most {MAX_HOSTS} host names or addresses" )) | 설정 화면 · 시간 설정 칸이 먼저 막는다 |
| entities/simulation_jobs.rs:176 | ("name must not be empty".to_owned()) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:179 | ( "rate must be a positive number".to_owned(), ) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:184 | ("seed must not be negative".to_owned()) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:187 | ( "cancel_rate must be between 0.0 and 1.0".to_owned(), ) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:206 | (format!("{field} must not be empty")) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:210 | ( "period_secs must be positive — a rule that never waits is a busy loop".to_owned(), ) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:215 | ( "jitter_secs must not be negative".to_owned(), ) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:220 | ( "priority must not be negative".to_owned(), ) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:225 | ( "limit must not be negative".to_owned(), ) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:230 | ( "extra_json must be a JSON object".to_owned(), ) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:237 | ("steps must be an array".to_owned()) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:241 | (format!("steps[{i}] must be an object")) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:244 | (format!( "steps[{i}].kind must be one of move \| pick \| drop \| work_instruction" )) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/simulation_jobs.rs:250 | (format!( "steps[{i}].target must not be empty" )) | 예약 창이 빈 값 · 주기를 막고, 화면에 없는 칸은 읽은 값을 그대로 보낸다 |
| entities/solution_overrides.rs:306 | (format!( "unknown override kind `{kind}` — expected one of {}", KINDS.join(", ") )) | 종류 · 대상 ID 는 화면이 지도에서 고른다 |
| entities/solution_overrides.rs:320 | ( "object_id must not be empty".to_owned(), ) | 종류 · 대상 ID 는 화면이 지도에서 고른다 |
| entities/solution_overrides.rs:325 | ( "object_id is longer than 200 characters".to_owned(), ) | 종류 · 대상 ID 는 화면이 지도에서 고른다 |
| entities/solution_overrides.rs:335 | (format!( "a robot override names the robot by its id, and `{trimmed}` is not one" )) | 종류 · 대상 ID 는 화면이 지도에서 고른다 |
| entities/solutions.rs:450 | (format!("unknown gate check: {key}")) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:454 | ( "reason is required to waive a gate check".to_owned(), ) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:649 | (format!( "invalid environment_profile: {}", body.environment_profile )) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:794 | ( "world_pack_hash is no longer an input — the world pack is produced at promotion; pin a background version with map_version_id instead" .to_owned(), ) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:944 | (format!( "{field} names {item} more than once" )) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:1268 | ( "robot_assignments must be an array".to_owned(), ) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:1279 | (format!("{ctx}.model_id must be a robot model id")) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:1287 | (format!( "{ctx}.model_id `{model_id}` is not a robot model" )) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:1292 | (format!( "{ctx}.count is retired — name the robot instances" )) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:1301 | (format!( "{ctx}.instances must name at least one robot instance" )) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:1312 | (format!( "{ctx}.instances must hold robot instance ids" )) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/solutions.rs:1727 | ( "a live solution stops gracefully; `immediate` is for a simulation".to_owned(), ) | 라이브에서는 즉시 정지 선택이 꺼져 있다 |
| entities/solutions.rs:1888 | (format!( "invalid environment_profile: {}", body.profile )) | 선택 칸 · 은퇴한 칸 · 배정 목록의 모양: 화면이 만들 수 없다 |
| entities/sw_autostart.rs:101 | (format!( "start_delay_secs must be 0 to {MAX_DELAY_SECS}" )) | 자동 시작 칸이 범위를 먼저 검사한다 |
| entities/sw_autostart.rs:106 | (format!( "start_order must be 0 to {MAX_ORDER}" )) | 자동 시작 칸이 범위를 먼저 검사한다 |
| entities/sw_instances.rs:348 | (format!( "{field} must be one of {}", allowed.join(" / ") )) | 설치본 폼의 선택 칸이 만들 수 없는 조합 |
| entities/sw_instances.rs:357 | ("host_name must not be empty".into()) | 설치본 폼의 선택 칸이 만들 수 없는 조합 |
| entities/sw_instances.rs:376 | ( "a software instance binds to at most one machine — set robot_instance_id or equipment_id, not both" .into(), ) | 설치본 폼의 선택 칸이 만들 수 없는 조합 |
| entities/sw_instances.rs:385 | ( "an instance that inherits from its host agent carries no organization of its own — clear organization_id or clear agent_instance_id" .into(), ) | 설치본 폼의 선택 칸이 만들 수 없는 조합 |
| entities/sw_instances.rs:398 | ( "robot_instance_id requires host_kind = Robot".into(), ) | 설치본 폼의 선택 칸이 만들 수 없는 조합 |
| entities/sw_instances.rs:403 | ( "equipment_id requires host_kind = Equipment".into(), ) | 설치본 폼의 선택 칸이 만들 수 없는 조합 |
| entities/sw_operations.rs:201 | (format!( "restart_policy must be one of {RESTART_POLICIES:?}" )) | 선택 칸 · 버튼이 정하는 낱말 |
| entities/sw_operations.rs:230 | (format!( "verb must be one of {}", VERBS.join(" / ") )) | 선택 칸 · 버튼이 정하는 낱말 |
| entities/sw_packages.rs:261 | ("name must not be empty".into()) | 폼이 이름을 요구한다 |
| entities/sw_releases.rs:141 | (format!( "unknown os '{raw}' (allowed: linux, windows, macos)" )) | 추가 창이 OS 선택 · 서명 형식(정규식) · 파일을 먼저 검사한다 |
| entities/sw_releases.rs:215 | ("package_id must be a UUID".to_owned()) | 추가 창이 OS 선택 · 서명 형식(정규식) · 파일을 먼저 검사한다 |
| entities/sw_releases.rs:219 | ("missing file field".to_owned()) | 추가 창이 OS 선택 · 서명 형식(정규식) · 파일을 먼저 검사한다 |
| entities/sw_releases.rs:437 | (format!("missing or empty field: {field}")) | 추가 창이 OS 선택 · 서명 형식(정규식) · 파일을 먼저 검사한다 |
| entities/sw_releases.rs:444 | (format!("invalid multipart upload: {err}")) | 추가 창이 OS 선택 · 서명 형식(정규식) · 파일을 먼저 검사한다 |
| entities/sw_releases.rs:452 | ("signature is not valid hex".to_owned()) | 추가 창이 OS 선택 · 서명 형식(정규식) · 파일을 먼저 검사한다 |
| entities/sw_releases.rs:456 | ("signature must be 64 bytes".to_owned()) | 추가 창이 OS 선택 · 서명 형식(정규식) · 파일을 먼저 검사한다 |
| entities/users.rs:222 | (format!( "note is longer than {NOTE_MAX_CHARS} characters" )) | 메모 칸이 글자 수를 먼저 막는다 |
| entities/users.rs:351 | (format!( "unknown kind '{k}' — one of {}", ACTIVITY_KINDS.join(", ") )) | 선택 칸 |
| entities/users.rs:419 | (format!("unknown role: {}", body.role)) | 선택 칸 |
| entities/users.rs:507 | (format!("unknown role: {}", body.role)) | 선택 칸 |
| entities/work_instruction_packs.rs:267 | ("too many steps".to_owned()) | 화면에서 닿을 수 없는 길이 |
| entities/protocols.rs:266 | medium must be one of {MEDIA:?} | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:298 | pause_limit_s is set on the equipment port that runs the protocol, not in the protocol | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:358 | {path}.timeout_s must be at least 1 | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:559 | {path}.key must not be empty | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:562 | {path}.key `{}` is used more than once | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:568 | {path}.name must not be empty | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:655 | signals.{direction} holds at most {SIGNALS_PER_DIRECTION} signals | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:672 | {path}.bit must be 0..=7 | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:675 | {path}.behavior must be one of {BEHAVIORS:?} | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:755 | {path}: unknown signal {name} | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:758 | {path}: duplicate signal {name} | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:766 | name must not be empty | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:770 | template must be one of {TEMPLATES:?} | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:775 | direction must be one of {DIRECTIONS:?} | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:783 | direction `both` needs branches — which way an exchange went is the equipment's answer, and nothing here reads it | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:789 | branches are only for direction `both` | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |
| entities/protocols.rs:1118 | name must not be empty | 규약 편집기에 그 칸이 없거나(pause_limit_s) 값이 잘려 들어가거나(선택 · 0..7 · 1 이상) 템플릿에서만 온다(방향 · 갈래 키 · 이름) |

## 관제 · 주문 시뮬레이터 (고치기 전 전수와 판정)

관제 `servers/fleet/src/serve.rs` = 135 자리(지시의 약 50 보다 많다). 지금 본문은 모두 맨 글자, 예외는 payload 409 하나(JSON `{error, reason_code}`).

| 자리(문장) | 수 | 상태 | 코드 |
|---|---|---|---|
| 토큰 거절 `e.as_str()` (대기 관제 `/status` · `/ws` 포함) | 33 | 401 | fleet.token_refused |
| fleet loop is not running / shutting down / did not answer | 26 | 503 | fleet.not_answering |
| 「… requires Administrator」 | 9 | 403 | fleet.administrator_required |
| JSON 본문 거절 `e.body_text()` | 10 | 400 | 없음(형식) |
| 설정 범위 `e.to_string()` 6 · 보관 `msg` 1 · 주문 `msg` 1 | 8 | 400 | 없음(화면이 범위를 먼저 막는다) |
| name the place · `elsewhere` · unknown outcome · rewind 창/마크 인자 | 5 | 400 | 없음(개발자) |
| query / scan / segment read failed · 주문 처리 실패 `detail` | 16 | 500 | 없음(내부 오류) |
| DB 미도달(설정 저장) | 6 | 503 | fleet.database_not_reached |
| 「… could not be saved; nothing changed」 | 5 | 500 | fleet.setting_not_saved |
| 보관 저장 실패 2 종 | 2 | 500 | fleet.retention_not_saved · _for_pair |
| recording 미설정(rewind · retention) | 3 | 503 | fleet.recording_off |
| indexing 미설정 | 1 | 503 | fleet.history_off |
| order ledger is not reached | 1 | 503 | fleet.ledger_not_reached |
| 주문 거절 대기 · 시작 중 · 멈추는 중 `refusal` | 1 | 503 | fleet.standby · starting · stopping |
| 비상정지 해제 불가 | 1 | 409 | fleet.no_estop_latched |
| 보류 임무 `hold_refusal`(상태 4 갈래, 튜플 1) | 1 | 404 · 409 · 400 | fleet.mission_not_held · not_resumable · not_redirectable · unknown_place |
| 로봇 없음(drive-limits · payload · breaker) | 3 | 404 | fleet.unknown_robot |
| payload 409 | 1 | 409 | held · under_way (값 그대로) |
| breaker 안 걸림 / 문 알람 없음 / 월드 예약 없음 / 읽지 못한 주문 아님 | 1 씩 | 409 · 409 · 409 · 404 | fleet.breaker_not_tripped · door_not_left_open · no_world_swap_reserved · order_not_unreadable |

`bundle_files.rs` 3 자리: 403 · 404(빈 본문) · 416(빈 본문, Content-Range 유지) — 문장만, 코드 없음(로봇만 읽는다).

`order-sim/src/http.rs` 6 자리: 401 order_sim.token_refused · 403 role_required · 409 not_started(한국어 문장 → 코드) · 409 withdrawal_not_taken · 502 fleet_unreachable · 404 unknown control action(코드 없음).

axum 이 스스로 내는 것: Path · Query 파싱 400, `/ws` 업그레이드 거절, 없는 경로 404, 메서드 405 → 라우터마다 `json_errors` 층(관제 3 라우터 + 시뮬레이터 1)이 본문으로 감싼다.
