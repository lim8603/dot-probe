# REQ-061 ADR-092 구현 — probe-net 접속 · gRPC 커넥터 · agent_client · 재동기화 동시 보내기 · 리뷰 004 수정

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #287(ADR-092 구현 · Master 가 앞 요청 REQ-060 과 같이 「이번 변경에 대한 리뷰」를 요청한 흐름) |
| 범위 | `0692797b..3ff169ed` 의 코드 커밋 다섯 — `4e7945b3`(새 크레이트 `core/probe-net` · Windows `SIO_TCP_INITIAL_RTO` `unsafe` 한 곳) · `6222bb02`(`probe_tls::grpc::connect` · `connect_lazy` · gRPC 호출부 13 곳 이동 · 에이전트 오류 사슬 이동) · `20249add`(`crate::agent_client` 추출 · 동작 불변) · `8c9db262`(`resync_running_solutions` 동시 8) · `d6dac58f`(리뷰 004 R1 · R2 수정). 설계 = ADR-092(Accepted) · 리뷰 003 A2 · A4 처리 절 |
| 렌즈 | 정확성 · `unsafe` 건전성 · 동시성 · OS 사이 동작 차이 · 시험이 실제로 가르는가 · 규칙 준수(code-comments · ADR-092 D1 – D5) |
| 배경 | Windows 는 닫힌 포트 거절에 약 2 s(SYN 재전송) · Linux 는 즉시 — 접속 실패의 의미를 우리 코드가 정하기로 했다. 의심 가는 곳 ① **`probe_net::dial` 의 시도 루프** — 여러 주소(`localhost` = `::1` · `127.0.0.1`)에서 일부만 거절 · 일부 무응답일 때의 결말 · 빠른 비거절 오류(네트워크 도달 불가)의 1 s 슬롯 대기 · 상한 경계(`end - now`)에서 시도 수 · Linux 에서 시도를 1 s 에 끊을 때 커널 재전송과의 경합 ② **`windows::no_syn_retransmissions`** — `TCP_INITIAL_RTO_NO_SYN_RETRANSMISSIONS`(u16 `0xFFFE`)를 `u8` 칸에 `0xFE` 로 넣는 것 · `Rtt: 0` 의 뜻 · 소켓 핸들 수명 · `SAFETY` 주석이 사실인가 ③ **tonic `connect_with_connector`** — TLS · `connect_timeout`(hyper-timeout)이 커넥터 위에서 그대로인가 · `connect_lazy` 재접속 · `tcp_nodelay` · URI 의 IPv6 호스트(`[::1]`) · 기본 포트 ④ 연결 상한 없던 호출자에 20 s(`DEFAULT_CONNECT_TIMEOUT`)를 준 것이 바깥 상한(관제 인계 요청 · 에이전트 받기 · 보고)과 어긋나지 않는가 ⑤ **A4 동시 보내기** — 「Running 솔루션마다 관제가 다르다(ADR-082)」 전제 · 이중화 짝 · 같은 관제를 가리키는 Running 솔루션이 둘 생기는 경로가 남았는가 · 스냅숏을 만들 때 연결을 쥔 채 RPC 를 기다리는 곳이 없는가 · 풀 상한 1 – 5 에서 동시 8 ⑥ `agent_client` 이동이 동작을 바꾸지 않았는가 ⑦ 리뷰 004 수정 둘(시각 없는 이름 제외 · 보고 대상 일치 · WSL `docker.exe`) |
| 기준점 | (비움 — REQ-060 과 같은 이유: 이 앞의 Pulse 병합분이 요청 · 보고서로 덮였는지 확인하지 않았다) |
