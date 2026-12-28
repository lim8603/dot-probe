# REQ-034 TASK-195 P6 — RT 대상 PC 측정 스크립트 (조용한 측정 · SMI 정지 대조 · 열 → CPU 매핑)

| 항목 | 내용 |
| --- | --- |
| 요청자 | **Pulse** (#244 · TASK-195 P6 · worktree `dot-probe-rt` 브랜치 `pulse/task-195`) — 메인 세션 #245 가 merge `ad297d52` 뒤 대신 작성 |
| 범위 | `pulse/task-195` 의 `ab433ae6` ~ `f0c26b7f`(9 커밋 · merge `ad297d52`). `deploy/rt-target/measure-latency.sh` · `quiet-for-measure.sh`(새 파일) · `watch-stalls.sh`(새 파일) · `README.md` · `.cowork/04_implementation/rt_target_pc_guide.md` §0-4 · §6-3 ~ §6-5 · `tasks/TASK-195.md`. **Rust 코드 변경 없음** |
| 렌즈 | **① `watch-stalls.sh` 의 SMI 초 ↔ 정지 시각 대조 (가장 중요)**: perf `-I` 의 상대 시각 + `smi.start` 로 벽시계를 환산하고 ±1.5 초 창으로 맞추는 것이 맞는가 · 창 폭이 우연 일치를 만들지 않는가 **② 바쁜 루프 감시**: 파이썬 · SCHED_OTHER · 격리 CPU 하나로 1 ms 급 공백을 놓치지 않는가 · 문턱 아래 잡음 **③ `quiet-for-measure.sh`**: 멈추는 서비스 목록이 Wi-Fi 재접속 · SSH 를 해치지 않는가(소켓 활성 · `systemctl isolate`) · 측정 뒤 되돌림 **④ `measure-latency.sh` 의 열 → CPU 매핑**: `--smp` 가 허용 CPU 순서대로 스레드를 놓는다는 전제 · 격리 CPU 누락 수정 · 디스크 쓰기 상한(8 MB/s) |
| 배경 | 결과 = 모든 CPU 동시 정지 1 ~ 2.3 ms 의 원인을 펌웨어 SMI 묶음으로 대조 · BIOS TPM 끄자 30 분 SMI 0 · 최대 35 ~ 100 µs(가이드 §6-3 ~ §6-5) · ADR-078 Amendment 1(플랫폼 인증 · 코어 선택 · 메모리 정책) · `docs/hardwares/realtime_cpu_core_planning.md` |
| 기준점 | `e3f5fee3` — 이 앞의 코드는 REQ-001 ~ 033 으로 보냈다(리뷰 006 수정 `7b222e5e` 이후는 별도 요청으로 보낸다) |
| 알려진 한계 | TPM 원인은 30 분 한 번의 정황(부하 2 시간 확정 시험 전) · 코어 7 꼬리의 원인 미상 · `watch-stalls.sh` 의 `load+disk` 는 여전히 상한 없는 `--hdd 2` · 시작 SSH 가 측정 내내 열려 있던 적이 있다(원격 자식이 출력을 붙잡음 — 원인 미조사) · 스크립트는 실물 RT PC 에서만 돌았다(자동 시험 없음) |
| 재현 테스트 | 시각 대조 · 매핑처럼 순서가 얽힌 지적은 재현 절차(입력 예 · 기대 출력)를 보고서에 함께 적어 주세요(PROP-006 D5). 셸 스크립트라 시험 하네스가 없다 — 고정 입력(perf · cyclictest 출력 조각)으로 판정 함수만 떼어 보는 방법을 제안해 주셔도 좋다 |
