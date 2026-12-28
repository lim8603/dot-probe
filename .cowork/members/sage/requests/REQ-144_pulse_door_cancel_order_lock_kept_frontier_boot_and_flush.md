# REQ-144 Pulse — 문 통과 직후 취소의 순서 잠금 · 로봇이 끝낸 작업 기록의 보존 · 부팅 복구 · 정상 종료 flush

| 항목 | 내용 |
| --- | --- |
| 요청자 | Pulse #504 (merge = Forge #507) |
| 범위 | `c3f61ffe`(리뷰 005 R1 · merge `d5393309`) · `pulse/boot-frontier` 전체 = `6e694550` · `1e15554e`(ADR-091 Am.1) · `2193a36d` · `d5f383e0` · `b57b1681`(리뷰 005 R2) · merge `93b4dc89`. 경로 = `servers/robot/src/{kept_frontier,fleet_link,fleet_link/mqtt,assembly,main,data_dir,dock_marker,lib}.rs` · `core/probe-runtime/src/safety_thread.rs` · `servers/robot-sim/src/main.rs` · `servers/fleet/src/fleet_core.rs`(시험) · 시험. 대조 기준 = 리뷰 `review_2026-11-27_005.md` 처리 절 · ADR-091 Am.1 · ADR-102(문) · ADR-085 |
| 렌즈 | 안전(취소 · 비상정지 뒤 문 · 주행) · 동시성(새 `Seat.order` 잠금과 기존 잠금 · 채널 송신의 순서 · 교착) · 작업 결과 보존(쓰기 실패 · rename · 정상 종료 · 강제 종료 · 재부팅 뒤 첫 프레임) · 시뮬레이터 판마다 기록 지우기 |
| 배경 | 리뷰 005 R1 · R2 가 모두 실결함. `pulse/boot-frontier` 는 이번에 처음 리뷰된다(Master 직접 지시 기능 · 재부팅 때 끝낸 태스크 · 임무 · 마지막 실패를 `frontier.pb` 에 보존). 게이트 = RT PC 리눅스 2,347 · 2,353 통과 · Windows 로봇 서버 · `probe-tests` 초록 |
| 기준점 | `af945467` — develop · R1 브랜치가 얹힌 자리 |

## 의심

- `Seat.order` 잠금을 쥔 채 `self.feed.control.send(start).await`(경계 채널) — 런타임이 채널을 비우지 못하는 동안 취소 · 인계 처리가 같이 막히는가.
- 출발이 먼저인 순서(취소가 주행을 보고 `CancelTask` 를 뒤에 보냄)는 결정적 시험이 없다.
- `FrontierKeeper` 쓰기 실패 재시도 · `flush` 시한 · Windows 의 `rename` 덮어쓰기.
- 재부팅 뒤 기록을 읽어 보고할 때 진행 중 태스크 · 경로를 되살리지 않는다는 계약(ADR-091 Am.1)과 관제 `watch_lost_work` 의 판정 순서.

## 알려진 한계

- 바이너리 수준의 「앞 쓰기 지연 중 정상 종료」 시험은 기록기에 시험 갈고리가 필요해 없다.
