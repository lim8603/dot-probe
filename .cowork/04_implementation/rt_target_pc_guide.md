# 실시간 타겟 PC 구축 가이드 (RT Target PC Guide)

> **목표: 주행 서버의 주 타겟(Linux + PREEMPT_RT · [ADR-078](../03_design_artifacts/adrs/ADR-078.md))이 되는 실물 PC 를, 이 문서만으로 같은 상태로 다시 꾸민다.** (TASK-195 P5 · 2026-10-03 신설)
>
> Windows 개발 머신의 재현 절차는 [`dev_environment_guide.md`](dev_environment_guide.md) 에 있다. 이 문서는 그 머신에서 원격으로 붙어 쓰는 **실시간 타겟 PC 한 대**를 다룬다. 이 PC 의 역할은 셋이다 — ① PREEMPT_RT 커널 위에서 주행 서버를 빌드 · 실행 · 디버깅 ② 지연 게이트(ADR-078 ④ · TASK-195 P6)를 재는 자리 ③ x86-64 기준선(ADR-078 R2).
>
> 각 절의 상태: **✅ 완료** · **⏳ 진행 중** · **📋 예정**. 예정 절은 할 일만 적고, 실행한 뒤 실측값과 함께 채운다.

---

## 0. 기준 스냅샷

2026-10-03 실측.

| 항목 | 값 |
|---|---|
| 호스트 이름 | `lim8603-K12` |
| 계정 | `lim8603`(설치 때 만든 관리자 · `sudo` 그룹) |
| 주소 | **유선 `192.168.0.136` 고정**(#268 · 공유기 DHCP 예약 · `enp4s0` · 기본 경로) · 무선 `192.168.0.137` 고정(Wi-Fi 5 GHz · 예비 = ssh `rtpc-wifi`) · Windows 개발 머신 = `192.168.0.135` 고정 — §2-6 |
| OS | Ubuntu 26.04.1 LTS (Resolute Raccoon) |
| 설치 직후 커널 | `7.0.0-38-generic` — `PREEMPT_DYNAMIC`, 실시간 아님 |
| 목표 커널 | `7.0.0-38-realtime` — 패키지 `linux-image-realtime` |

### 0-1. 하드웨어

| 부품 | 사양 | 비고 |
|---|---|---|
| CPU | AMD Ryzen 7 H 255 w/ Radeon 780M | Zen 4 · 8코어 16스레드 · 최대 4.97 GHz · L2 1 MiB × 8 · L3 16 MiB 하나 · NUMA 1 |
| 메모리 | DDR5-5600 32 GB × 2 = 64 GB | OS 에 보이는 것은 55 GiB — 내장 GPU 가 BIOS 에서 예약한 몫으로 추정(§5) |
| 메인 디스크 | Crucial T500 1 TB (NVMe PCIe 4.0) · `nvme1n1` | OS · 저장소 |
| 서브 디스크 A | HP EX950 512 GB · `nvme0n1` | 빌드 산출물(`cargo` `target/`) → `/data/build` |
| 서브 디스크 B | HP EX950 512 GB · `nvme2n1` | 로봇 PC 역할의 SQLite · InfluxDB 데이터 → `/data/db` |
| 그래픽 | 내장 Radeon 780M | 별도 GPU 없음 |
| 무선 | MediaTek MT7922 (Wi-Fi 6E) · `wlp3s0` · 드라이버 `mt7921e` · MAC `44:f7:9f:0d:93:1d` | **기본 연결** — 로봇과 같은 조건(§2-6) |
| 유선 LAN × 2 | Realtek RTL8125 2.5GbE · 드라이버 `r8169` · `eno1`(MAC `84:47:09:a4:3e:db`) · `enp4s0`(MAC `84:47:09:a4:3e:df`) | `enp4s0` = EtherCAT 전용 · `eno1` = 예비(§2-6) |

디스크를 나누는 이유: 지연을 재는 동안 빌드 I/O · DB I/O 가 OS 디스크와 섞이지 않게 한다(Master 승인 2026-10-03). `nvmeN` 번호는 부팅마다 바뀔 수 있으므로 **설정에는 언제나 UUID** 를 쓴다(§3 스크립트가 그렇게 한다).

### 0-2. CPU 토폴로지

`lscpu -e` 기준. 물리 코어 하나에 논리 CPU 둘(SMT)이고, **CPU n 과 n+8 이 같은 물리 코어**다.

| 물리 코어 | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
|---|---|---|---|---|---|---|---|---|
| 논리 CPU | 0, 8 | 1, 9 | 2, 10 | 3, 11 | 4, 12 | 5, 13 | 6, 14 | 7, 15 |

실시간 코어를 격리할 때는 형제 둘을 함께 격리하거나 SMT 를 끈다 — 형제는 캐시와 실행 유닛을 나눠 써서 한쪽 부하가 다른 쪽 지터가 된다(§6 에서 실측으로 고른다).

### 0-3. 설치 직후의 실시간 관련 상태

| 항목 | 설치 직후 | 의미 |
|---|---|---|
| `/sys/kernel/realtime` | 없음 | 실시간 커널이 아니다. `probe-runtime` 의 `realtime.mode = auto` 는 여기서 실시간 기본값을 켜지 않는다 |
| 클럭 드라이버 · 정책 | `amd-pstate-epp` · `powersave` | 부하에 따라 클럭이 크게 오르내린다 — 지터 원인 |
| idle 상태 | POLL · C1(1 µs) · C2(18 µs) · C3(**350 µs**) | 깊은 C-state 에서 깨어나는 시간이 그대로 지연이 된다 |
| `ulimit -r` (rtprio) | 0 | 일반 사용자는 `SCHED_FIFO` 를 못 건다 |
| `ulimit -l` (memlock) | 8 MiB | `mlockall` 이 실패한다 |
| 부트 인자 | `quiet splash crashkernel=…` | 격리 설정 없음 |

### 0-4. 플랫폼 프로필 — 인증 진행 중

ADR-078 Amendment 1 A1 의 「플랫폼 프로필」. 인증이 끝나면 이 표가 이 플랫폼에 로봇을 설치할 때 적용하는 값이 된다.

**TPM 은 플랫폼마다 측정으로 정한다**(Master #249). BIOS 에서 TPM 을 끄는 것은 필수 설치 절차가 아니다 — 이 미니 PC 는 fTPM 이 SMI 를 불러 꺼야 했지만, 로봇 제조사의 PC 가 모두 그렇지는 않다. 플랫폼 프로필과 설치 점검에는 가능하면 **TPM 켬 / 끔 각각의 SMI · 지터 측정 결과**를 넣고, 끌지는 그 장비의 결과로 판단한다(절차 = [`deploy/rt-target/README.md`](../../deploy/rt-target/README.md) §Platform check — 켬 · 끔 각각 `measure-latency.sh` → `platform-check.py` 로 나란히 · 측정 기록 `system.txt` 에 TPM 상태가 남는다). 아래 BIOS · 판정 줄은 **이 미니 PC 의 검증 결과**다.

**이 PC 의 TPM 검증**(`platform-check.py` · 예산 = 격리 CPU 500 µs · 2 ms 넘는 표본 0):

| 기록 | TPM | 구간 | 길이 | 전 CPU 최대 µs | 격리 최대 µs | 격리 99.9 % µs | SMI / CPU | 판정 |
|---|---|---|---|---|---|---|---|---|
| `2026-10-03-memory-quiet` | 켬(출고) | 무부하 | 10 분 | 82 | 82 | 10 | 0 | 합격 |
| `2026-10-03-memory-quiet` | 켬(출고) | 부하 | 30 분 | 1597 | 1457 | 19 | 5 | **불합격** |
| `2026-10-05-final` | 끔(BIOS) | 무부하 | 10 분 | 71 | 47 | 7 | 0 | 합격 |
| `2026-10-05-final` | 끔(BIOS) | 부하 | 30 분 | 91 | 44 | 15 | 0 | 합격 |

TPM 끔의 SMI 0 은 이 표의 30 분에 더해 `watch-stalls.sh` 105 분(30 + 75)까지 누적 145 분이다(§6-5).

**인증 기록 `2026-10-10-full2`**(`certify.sh` 한 번 · 단계마다 10 분 · 18:22 – 19:42 · TPM 끔 · 데이터 계층 정지 · 정숙화 · **추적 단계 포함(sudo 사본 · 무인)** · **모든 부하 단계 = 같은 부하**(`load.sh` — CPU · 메모리 · 소켓 + 8 MB/s `fsync` 쓰기) · 주행 서버 = `209fedf1` release 18:20 빌드 · 원자료 = RT PC `~/src/dot-probe-records/rt-cert/2026-10-10-full2` · `profile.md`) — **합격**. 이 기록이 앞선 `2026-10-10-full`(주행 서버 단계에 디스크 쓰기 없음 · 추적 건너뜀 · 리셋 · 충전 해제 수정 전 바이너리)을 대신한다:

| 측정 | 값 | 판정 |
|---|---|---|
| cyclictest 무부하 | 전 CPU 최대 86 µs · 격리 최대 86 · 격리 99.9 % 7 · SMI 0 | 합격 |
| cyclictest 부하 | 전 CPU 최대 83 µs · 격리 최대 44 · 격리 99.9 % 17 · SMI 0 · zram 쓰기 474 545 쪽 | 합격 |
| 추적 — 하드웨어 잡음(무부하) | 격리 CPU 6 · 7 = 0 µs · 형제 14 · 15 = 최대 1 µs · 잡무 CPU 최대 16 µs(NMI 53 – 57 회 · 격리 넷은 0) | 표시만 |
| 추적 — timerlat 무부하 · 부하(사용자 스레드 깨어남) | 무부하: 격리 최대 56 – 117 µs(99.9 % 9) / 부하: 격리 최대 47 – 154 µs(99.9 % 18 – 61) · B 쌍(7 · 15)이 가장 길다 | 표시만 |
| 추적 — 자동 분석(부하 · 문턱 300 µs) | 10 분 동안 문턱을 넘은 깨어남 없음 · 최악 117 µs | 표시만 |
| 주행 서버 실시간 스레드(부하 · `virtual_safety_fields` · SCHED_FIFO · R = CPU 6) | 안전 응답 최대 109 µs(99.9 % 84 · 틱 61 004) · 제어 129 µs(99.9 % 88 · 30 502) · 장치 다섯 82 – 119 µs · 초과 0 | C2 합격(예산 안전 500 · 제어 1 000) |
| 이용률 C1 | 실행 시간 최대 ÷ 주기 합 0.42 %(안전 24 µs / 10 ms · 제어 21 µs / 20 ms · 장치 각 2 – 18 µs / 50 ms) | 합격(한도 50 %) |
| 주행 서버 무부하 CPU | 주행 서버 3.3 % · 잡무 12 CPU 합계 5.5 %(CPU 0 이 1.8 % 로 가장 바쁨) | 표시만 — 알고리즘은 stub |

디스크 쓰기를 넣은 부하에서도 주행 서버의 응답은 앞선 기록보다 나빠지지 않았다(안전 124 → 109 · 제어 146 → 129 µs — 차이는 실행마다의 흔들림 범위로 본다). 기록의 추적 원인 줄은 `d21ab4bc` 이전 도구가 `cause.txt` 의 마지막 줄을 옮겨 표의 합계 줄을 적었다 — 고친 도구로 `profile.md` 를 다시 만들었다.

〔관찰 · 원인 미확인〕 무부하에서 **B 코어 쌍(CPU 7 · 15)만** 99.9 % 125 · 136 µs 다(R 쌍 6 · 14 = 8 · 14 µs). 10-05 최종 측정은 넷 모두 7 µs 였고 커널 · 부트 인자 · TPM · 거버너가 같다. 부하에서는 47 µs 안이다. 누적 절전 상태(C3 · 선언 지연 350 µs) 횟수는 네 CPU 가 비슷해 단정할 근거가 없다. 지금 B 코어에는 실시간 스레드가 없다(버스 마스터가 생길 때 쓴다). **재측정 `2026-10-10-bcore-idle`(16:08 · 무부하 10 분)에서는 재현되지 않았다** — 격리 넷 99.9 % 7 – 14 µs · 최대 43 – 79 µs(10-05 와 같은 수준). 인증의 무부하 단계는 컨테이너 정지 · 앞선 측정 중단 1 분 뒤에 시작했다 — 그 여파일 수 있으나 확인하지 않았다. `2026-10-10-full2` 의 무부하 단계에서도 재현되지 않았다(격리 99.9 % 7 µs).

| 항목 | 값 | 근거 |
|---|---|---|
| 플랫폼 | Ryzen 7 H 255 · 보드 GMKtec NucBox K12(미니 PC) · BIOS AMI `K12 2.07`(2026-07-10) · 커널 `7.0.0-38-realtime` | A1 — 단위 = CPU + 보드 + BIOS + 커널 |
| 실시간 코어 | 물리 코어 6 · 7 = 논리 `6-7,14-15` · 잡무 `0-5,8-13` | A2 규칙 — `rt-cpus.py 2` 의 답 (§6-1) |
| CPU 활용 계획 | 코어 0 = H0(OS 잡무 · 인터럽트) · 1~5 = H(알고리즘 · 통신 · DB · 에이전트) · **6 = R**(안전 · 장치 I/O · 제어를 CPU 6 하나에) · **7 = B**(EtherCAT 예비) · R · B 의 형제 14 · 15 는 비움 | A5 · Master 확정 2026-10-03 · [`docs/hardwares/realtime_cpu_core_planning.md`](../../docs/hardwares/realtime_cpu_core_planning.md) §8 |
| 부트 인자 | `isolcpus=managed_irq,domain,6-7,14-15 nohz_full=6-7,14-15 rcu_nocbs=6-7,14-15 irqaffinity=0-5,8-13` | `setup-2-isolate.sh` |
| 메모리 | 디스크 스왑 끔 · zram 1/4 상한 4 GiB(zstd) | A3 · `setup-3-memory.sh` |
| BIOS | Aptio `2.22.1293` · **TPM Support Disabled**(2026-10-03 — 출고 값 Enabled · §6-5) · 나머지 출고 값: Power Mode `Balance` · Fan Mode CPU/SYS `Automatic` · SMT · Core Performance Boost · SVM · IOMMU Enabled · BIOS Hot-Plug Support Enabled · Above 4G Enabled · ReBAR · SR-IOV Disabled · Wake On LAN Enabled · Secure Boot Disabled · Fast Boot Enabled. C-state · USB 레거시 항목은 노출되지 않는다 | §6-5 · 설정 화면 진입 = `sudo systemctl reboot --firmware-setup`(Fast Boot 라 `Del` 이 잘 안 먹는다) |
| 형제 스레드 사용 | 격리 넷 동시 측정(부하 10 분): R 의 형제 14 최대 58 µs · B 쌍 7 · 15 는 112 · 124 µs — 판정은 SMI 해결 뒤. **TPM 끔 최종 측정(2026-10-05 · 부하 30 분): 격리 넷 최대 41~44 µs** — B 쌍의 꼬리가 사라졌다(이 측정만으로 원인 단정 못 함 · 차이는 TPM 끔) | A2 · §6-3 |
| 판정 | **출고 BIOS = 미달** — 부하 중 약 30 분에 한 번 SMI 묶음(1 초에 5 회)이 모든 CPU 를 최대 2.3 ms 멈춘다. **BIOS TPM 끔 = 합격**(2026-10-05): SMI 0 누적 145 분(30 + 75 + 40 · 75 분은 전원 차단으로 중단된 2 시간 시험) · 최종 측정 `~/src/dot-probe-records/rt-baseline/2026-10-05-final` — 무부하 10 분 전 CPU 최대 39~71 µs · 99.9 % 5~19 µs / 부하 30 분 전 CPU 최대 35~91 µs · 99.9 % 14~16 µs · **격리 CPU 최대 41~44 µs**(안전 예산의 약 9 %) · 범위 밖 표본 0 · 스왑 쓰기는 zram 뿐(SSD 무관). TPM 처리 = 이 PC 는 BIOS 끔 유지(ADR-058 로봇 키 보관 때 재검토) — 다른 플랫폼에 옮기는 규칙이 아니라 이 PC 의 측정 결과(위 머리말) | 예산: 안전 500 µs · 제어 1 ms · §6-5 |

---

## 1. OS 설치 ✅

Master 가 직접 했다.

1. Ubuntu 26.04 데스크톱을 메인 디스크(1 TB)에 설치 — 루트 ext4 하나 + EFI 1 GB, 스왑은 파일(`/swap.img` 8 GB).
2. 서브 디스크 둘은 ext4 로 포맷만 하고 마운트하지 않았다(마운트는 §3 스크립트).
3. 드라이버 업데이트 · 한글 입력 · 로캘(`ko_KR`) 설정.

> 로캘이 한국어라서 명령 출력이 한국어로 나온다. 스크립트 · 문서에서 출력을 grep 할 때는 `LANG=C` 를 붙인다(예: `LANG=C apt-cache policy …` — 붙이지 않으면 `Candidate` 가 `후보` 로 나온다).

---

## 2. 원격 접속 ✅

Windows 개발 머신에서 SSH(`rtpc`) 또는 Orca(`rtpc-orca` 로 짝지은 서버 · `tooling_environment_guide.md` §6 「다른 PC」) 어느 쪽으로든 붙는다. AI 세션도 둘 중 어느 쪽이든 쓴다.

### 2-1. PC 쪽

```bash
sudo apt install -y openssh-server
hostname -I; whoami        # 주소와 계정 확인
```

### 2-2. Windows 쪽 — 키 만들기

이 PC 전용 키를 따로 만든다. AI 세션이 비대화식으로 쓰므로 패스프레이즈는 걸지 않는다.

```bash
ssh-keygen -t ed25519 -f ~/.ssh/id_ed25519_rtpc -N "" -C "probe-dev@windows->rtpc"
```

### 2-3. 공개키 보내기 — 처음 한 번은 비밀번호로

PC 화면에서 키를 손으로 타이핑할 필요는 없다. 처음 설치한 `openssh-server` 는 비밀번호 로그인을 허용하므로, 비밀번호로 한 번 접속하면서 공개키를 파일째 보낸다.

**Git Bash 에서 보낸다**(권장):

```bash
cat ~/.ssh/id_ed25519_rtpc.pub | ssh lim8603@192.168.0.137 'mkdir -p ~/.ssh && chmod 700 ~/.ssh && cat >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys'
```

> ⚠ **함정 — PowerShell 파이프는 키를 망가뜨린다.** `Get-Content … | ssh …` 로 보내면 PowerShell 이 줄 앞에 UTF-8 BOM 을 붙이고(실측에서 두 번) 줄 끝에 CR 을 붙인다. sshd 는 그 줄을 키로 읽지 못해 `Permission denied (publickey,password)` 로 거절한다. 확인 = PC 에서 `cat -A ~/.ssh/authorized_keys` — 줄이 `M-oM-;M-?` 로 시작하거나 `^M$` 로 끝나면 이 경우다. 고치기(PowerShell 에서 · `` `$ `` 는 PowerShell 이 `$` 를 변수로 읽지 않게 하는 표기):
>
> ```powershell
> ssh lim8603@192.168.0.137 "sed -i -e 's/^\(\xEF\xBB\xBF\)*//' -e 's/\r`$//' ~/.ssh/authorized_keys; cat -A ~/.ssh/authorized_keys"
> ```

### 2-4. Windows 쪽 — 접속 이름 등록

`~/.ssh/config`(= `C:\Users\<user>\.ssh\config` — Git Bash 와 PowerShell 의 `ssh` 가 같은 파일을 읽는다):

```
Host rtpc
    HostName 192.168.0.136
    User lim8603
    IdentityFile ~/.ssh/id_ed25519_rtpc
    IdentitiesOnly yes
    ServerAliveInterval 30
```

확인: `ssh -o BatchMode=yes rtpc 'echo OK'` 가 비밀번호를 묻지 않고 `OK` 를 찍으면 된다.

### 2-5. `sudo`

`sudo` 비밀번호는 Master 만 입력한다(AI 세션은 비밀번호를 다루지 않는다). 그래서 루트 작업은 **스크립트 파일로 묶어 저장소에 두고**, Master 가 Windows 에서 한 번에 실행한다 — `ssh -t` 의 `-t` 가 비밀번호 프롬프트를 띄운다.

```powershell
ssh -t rtpc "sudo bash ~/<스크립트>.sh <인자>"
```

### 2-6. 네트워크 — 무선이 기본 · 주소 고정 ✅

**무선(Wi-Fi 5 GHz · `wlp3s0`)이 이 PC 의 기본 연결이다 — 일부러 그렇게 둔다**(Master 2026-10-03). 고정 로봇을 빼면 로봇은 무선으로 관제와 통신하므로, 타겟 PC 도 현장과 같은 조건에서 돌린다.

- **무선을 측정 조건에 넣는다.** 무선 드라이버의 IRQ · 전원 절약 · 재전송은 실물 로봇에도 있는 부하다. 지연 기준선(§5)은 무선이 붙은 채로 재고, 튜닝(§6)은 그 IRQ 를 실시간 코어 밖으로 옮기는 것까지 포함한다.
- **유선 두 포트의 자리.** `enp4s0` = **EtherCAT 전용**(ADR-078 ⑥ · TASK-195 P7 — 버스 마스터는 NIC 하나를 통째로 쓴다). `eno1` = 비워 둔다 — 필요해지면(예: 무선 조건과 무관한 대용량 전송) 그때 쓴다. 어느 물리 포트가 어느 이름인지는 케이블을 꽂고 `ip -br link` 에서 `UP` 으로 바뀌는 쪽으로 확인한다.
- **주소를 고정한다 — 공유기의 DHCP 예약으로.** 공유기 관리 화면에서 무선 MAC(`44:f7:9f:0d:93:1d`)에 지금 주소(`192.168.0.137`) 또는 새 주소를 예약한다. PC 설정은 DHCP 그대로 두므로, PC 를 다른 망으로 옮겨도 설정을 되돌릴 필요가 없다. 공유기를 만질 수 없는 망에서만 PC 쪽 고정(NetworkManager `ipv4.method manual`)을 쓴다.
- 주소가 바뀌면 Windows 쪽 `~/.ssh/config` 의 `HostName` 과 §0 표를 고친다.

**유선 (#268 · 2026-10-09).** 랜선을 더해 유선 `enp4s0` 을 공유기 DHCP 예약으로 `192.168.0.136` 에 고정했다. 기본 경로는 유선(metric 100)이고 무선(600)은 예비다 — `rtpc` = 유선 · `rtpc-wifi` = 무선(같은 키 · 같은 호스트 키). 빌드 결과 · DB 처럼 큰 전송은 유선으로 다닌다. 새 주소는 `known_hosts` 에 없으므로, 이미 검증된 연결로 `/etc/ssh/ssh_host_ed25519_key.pub` 을 읽어 그 주소로 등록한다(`ssh-keyscan` 으로 긁지 않는다).

**실측 (2026-10-03).** Master 가 공유기에서 두 머신의 주소를 고정했다 — 타겟 PC `192.168.0.137`(PC 쪽 NetworkManager 는 `ipv4.method auto` 그대로) · Windows 개발 머신 `192.168.0.135`. 관제 · Solution 을 Windows 에서 띄우고 타겟 PC 의 주행 서버가 붙는 구성에서 양쪽 주소가 모두 바뀌지 않는다.

> 이름(`<호스트>.local` · mDNS)으로 붙는 방법은 이 망에서 안 된다 — Windows 가 `lim8603-k12.local` 을 공인 주소(통신사 DNS 응답)로 풀었다. 주소로 붙는다.

---

## 3. 1단계 루트 설정 ✅

스크립트 = [`deploy/rt-target/setup-1-root.sh`](../../deploy/rt-target/setup-1-root.sh). 여러 번 실행해도 결과가 같다(이미 한 것은 건너뛴다).

```bash
# Windows Git Bash — 스크립트를 PC 홈으로 복사
scp deploy/rt-target/setup-1-root.sh rtpc:~/
```

```powershell
# 인자 = 빌드용 파티션 · DB 용 파티션 (lsblk 로 확인한 서브 디스크)
ssh -t rtpc "sudo bash ~/setup-1-root.sh /dev/nvme0n1p1 /dev/nvme2n1p1"
```

| 단계 | 하는 일 |
|---|---|
| 1 | 서브 디스크를 UUID 로 `/etc/fstab` 에 등록(`noatime` · `nofail`) → `/data/build` · `/data/db` 마운트 → 소유자를 실행한 사용자로. 기존 파일은 지우지 않고 목록만 찍는다 |
| 2 | 설치 — RT 커널(`linux-image-realtime` · `linux-headers-realtime` · `linux-tools-realtime`) · 측정 도구(`rt-tests`(`cyclictest`) · `stress-ng` · `trace-cmd` · `perf`) · 빌드 도구(`build-essential` · `pkg-config` · `protobuf-compiler` · `git` · `curl` · `gdb` · `lldb`) |
| 3 | `realtime` 그룹을 만들고 사용자를 넣는다 → `/etc/security/limits.d/99-realtime.conf` 로 그 그룹에 `rtprio 95` · `memlock unlimited` |
| 4 | RT 커널을 기본 부팅 항목으로 고정한다 — `/etc/default/grub.d/91-probe-realtime-kernel.cfg` 가 `update-grub` 때마다 설치된 가장 새 RT 커널을 `GRUB_TOP_LEVEL` 로 맨 앞에 둔다 → `update-grub` → 기본 항목의 커널이 `-realtime` 이 아니면 실패로 멈춘다 |

- RT 커널은 **Ubuntu Pro 없이 기본 저장소(main)** 에 있다. `linux-image-realtime` 은 메타 패키지라 `apt upgrade` 가 RT 커널을 함께 올린다. **다만 판이 generic 보다 늦게 따라온다** — 설치 시점에는 둘 다 7.0.0-38 이었지만, 2026-12-14 `apt upgrade` 가 generic 만 7.0.0-48 로 올렸다(RT 는 7.0.0-44 가 최신). `GRUB_DEFAULT=0` 은 가장 높은 판을 띄우므로 12-16 부팅부터 generic 커널이 떴다. 4 단계의 drop-in 이 이를 막는다.
- `rtprio` 95 = `probe-runtime` 의 실시간 스레드 우선순위(안전 80 · 장치 I/O 75 · 제어 70 — TASK-195 P2)보다 위, 커널의 최상위(99) 아래.
- 그룹 · 한도는 **다시 로그인해야** 먹는다(재부팅이 그 일을 한다).
- 부트 인자는 이 단계에서 건드리지 않는다 — 튜닝하지 않은 RT 커널의 기준선을 먼저 재야 튜닝의 효과를 숫자로 볼 수 있다.

---

## 4. 재부팅과 RT 커널 확인 ✅

```bash
sudo reboot
# 다시 붙어서
ssh rtpc 'uname -v; cat /sys/kernel/realtime; ulimit -r; ulimit -l; id -nG; findmnt /data/build /data/db'
```

기대값: `uname -v` 에 `PREEMPT_RT` · `/sys/kernel/realtime` = `1` · `ulimit -r` = 95 · `ulimit -l` = `unlimited` · 그룹에 `realtime` · 두 디스크 마운트.

RT 커널이 기본으로 뜨지 않으면 → §3 4 단계의 drop-in(`/etc/default/grub.d/91-probe-realtime-kernel.cfg`)이 있는지 · `GRUB_DEFAULT` 가 0 인지 본다.

**실측 (2026-10-03).** 기대값 모두 맞았다.

| 항목 | 결과 |
|---|---|
| 커널 | `7.0.0-38-realtime #38.1-Ubuntu SMP PREEMPT_RT` · `/sys/kernel/realtime` = 1 |
| 기본 부팅 항목 | GRUB 을 건드리지 않았는데 RT 커널이 떴다(`GRUB_DEFAULT=0` — 같은 판이면 `realtime` 이 `generic` 보다 앞에 정렬된다). generic 커널은 고급 메뉴에 남아 비상용이 된다. 〔2026-12-19〕 generic 판이 앞서면 generic 이 뜬다(§3 2 단계 아래) → 4 단계 drop-in 으로 고정 |
| 한도 · 그룹 | `rtprio` 95 · `memlock` unlimited · `realtime` 그룹 |
| 서브 디스크 | 둘 다 비어 있었다(`lost+found` 만) · 각 445 GB 여유. **재부팅 뒤 NVMe 번호가 바뀌었다** — 빌드 디스크가 `nvme0n1` → `nvme1n1`. UUID 로 등록했으므로 마운트는 맞다(§9) |
| 도구 | `cyclictest` · `stress-ng` · `perf` · `trace-cmd` · `protoc` 3.21.12 · `gdb` 17.1 · `lldb` 21 |

---

## 5. 기준선 측정 — 튜닝 전 ✅

TASK-195 P6 의 출발점. 스크립트 = [`deploy/rt-target/measure-latency.sh`](../../deploy/rt-target/measure-latency.sh) — 일반 사용자로 돈다(`realtime` 그룹).

```bash
# 측정 중 SSH 가 끊겨도 계속 돌도록 분리해서 띄운다 — 무부하 10 분 + 부하 10 분 · 결과는 작업 파일 자리(§7)에
ssh rtpc 'nohup setsid bash ~/src/dot-probe/deploy/rt-target/measure-latency.sh ~/src/dot-probe-records/rt-baseline/<날짜>-<조건> 10m > ~/src/dot-probe-records/rt-baseline/<날짜>-<조건>.log 2>&1 < /dev/null &'
# 끝나면 <출력 폴더>/done 이 생긴다. 요약 = idle.summary · load.summary
```

| 조건 | 내용 |
|---|---|
| 측정기 | `cyclictest` — 모든 논리 CPU 에 스레드 하나씩 · `SCHED_FIFO` 95 · 주기 1 ms · `mlockall` · 히스토그램 2000 µs |
| `--laptop` | `cyclictest` 가 `/dev/cpu_dma_latency` 를 0 으로 잡지 않게 한다 — 그것을 잡으면 깊은 C-state 가 꺼져 **설정하지 않은 PC 의 실제 값이 가려진다**. 튜닝(§6)에서 C-state 를 다룰 때 이 차이를 따로 잰다 |
| 부하 | `stress-ng` — CPU 16 · 메모리 4 × 4 GB · 소켓 2 + 디스크 쓰기(`/data/build`). 디스크 쓰기는 2026-10-03 저녁까지 `stress-ng --hdd 2`(상한 없이 약 375 MB/s — 반나절에 2.5 TB) → 이후 1 초에 8 MB · `fsync`(§6-4) |
| 무선 | 연결된 채로(§2-6) |
| 측정 중 | PC 를 쓰지 않는다 — 데스크톱 조작 · SSH 명령도 부하가 된다 |

판정 기준: ADR-078 R4 권고(주기의 5 % — 안전 10 ms 주기에 500 µs · 제어 20 ms 주기에 1 ms)를 시작점으로 실측과 비교.

**시험 실행 (10 초씩 · 2026-10-03).** 스크립트 확인용. 무부하 최대 30 µs · 부하 최대 40 µs · 99.9 % 는 무부하 4~12 µs · 부하 16~21 µs. 10 초는 드문 튐을 잡기에 짧다 — 판정은 아래 본 측정으로.

> ⚠ 첫 본 측정은 PC 에서 Firefox 를 쓰는 중에 시작되어 버리고 다시 쟀다. **측정 전에 데스크톱 프로그램을 모두 닫는다.**

**본 측정 (2026-10-03 09:26 · 무부하 10 분 + 부하 10 분 · 튜닝 전).** 원자료 = PC 의 `~/src/dot-probe-records/rt-baseline/2026-10-03-untuned/`(`*.hist` · `*.summary`). 각 조건 약 960 만 표본(16 CPU × 1 kHz × 600 s).

| 조건 | 평균 | 99.9 % (CPU 별) | 최대 (CPU 별) | 50 µs 초과 | 1 ms 초과 |
|---|---|---|---|---|---|
| 무부하 | 3~6 µs | 4~9 µs | 23~55 µs | 1 표본 | 0 |
| 부하 | 4~10 µs | 16~23 µs | **977~2095 µs** | 147 표본 | 20 표본 |

- **무부하는 충분히 좋다** — 튜닝 없이 최대 55 µs. 예산(500 µs · 1 ms)의 10 분의 1 이하다.
- **부하에서는 99.9 % 까지 좋지만 꼬리가 예산을 넘는다.** 200 µs 를 넘은 표본은 CPU 마다 약 3 개로 거의 같다 — **10 분 동안 약 세 번, 모든 CPU 가 동시에 0.5~2 ms 멈췄다**는 뜻이다. 한 코어의 문제가 아니라 시스템 전체가 멈추는 사건이다. 후보 = 펌웨어 · 하드웨어 개입(SMI 등) · 전원 · 클럭 전환 · 부하 도구 자체의 시작과 끝(대용량 메모리 매핑 · 해제). 원인은 §6 에서 추적한다.
- 판정: 튜닝 전 상태로는 **안전 주기 예산(500 µs)을 넘는다.** §6 의 첫 일은 이 동시 정지의 원인 찾기다.

**비교 측정 — Deskflow 를 끄고 부하만 10 분 (2026-10-03 09:56).** 첫 본 측정 동안 Windows 에서 쓰는 Deskflow(키보드 · 마우스 공유) 포인터가 이 PC 로 한두 번 넘어왔다(Master). 원자료 = `~/src/dot-probe-records/rt-baseline/2026-10-03-load-no-deskflow/`.

| 조건 | 99.9 % (CPU 별) | 최대 (CPU 별) | 200 µs 초과 |
|---|---|---|---|
| 부하 · Deskflow 켬 (첫 측정) | 16~23 µs | 977~2095 µs — **16 CPU 모두** | CPU 마다 약 3 (동시) |
| 부하 · Deskflow 끔 | 16~27 µs | 14 CPU 는 42~112 µs · **CPU 7 = 3982 µs · CPU 13 = 4289 µs** | CPU 7 에 4 · CPU 13 에 1 (따로따로) |

- **모든 CPU 가 동시에 멈추는 사건은 사라졌다.** 포인터가 넘어오면 GNOME 이 커서를 다시 그리고 내장 GPU 드라이버가 움직인다 — 이 경로와 관련이 있어 보인다. 측정 한 번씩이라 단정하지는 않는다.
- **대신 한 CPU 만 수 ms 멈추는 사건이 따로 있다**(최대 4.3 ms). 크기로는 첫 측정보다 나쁘다. 한 CPU 에서 `SCHED_FIFO` 95 를 밀어낼 수 있는 것은 그 CPU 의 `migration` 스레드(99)와 선점을 막는 커널 구간뿐이다 — 원인은 추적으로 찾는다(§6).
- 측정 뒤 Deskflow 는 원래 환경(Wayland 세션 변수)으로 다시 띄웠다.

---

## 6. 실시간 튜닝 📋

기준선과 비교하며 한 가지씩 바꾸고 다시 잰다.

### 6-1. 실시간 코어 선택 — 규칙과 사유 (ADR-078 Amendment 1 A2)

**규칙은 모든 로봇에 같게, 번호는 기계마다 그 규칙으로 계산한다.** 구현 = [`deploy/rt-target/rt-cpus.py`](../../deploy/rt-target/rt-cpus.py) — 출력 `<격리> <잡무>`.

| 기준 | 사유 | 이 PC |
|---|---|---|
| 물리 코어 단위(형제 함께) | 형제는 실행 유닛 · L1 · L2 를 나눠 쓴다 | n 과 n+8 이 형제 → 코어 6 = CPU 6 · 14 |
| CPU 0 코어 제외 | 부팅 CPU 에 ACPI 등 레거시 인터럽트 · 커널 잡무 | ACPI 인터럽트(9)가 CPU 0 쪽 |
| 뒤 번호 코어부터 N 개(기본 2) | 커널 · 도구가 앞 번호부터 채운다 · 기계마다 같은 답 | 코어 6 · 7 |
| 번호를 손으로 적지 않는다 | 번호는 보드 펌웨어가 매긴다 — 형제 (n, n+8) · (n, n+1) · SMT 끔이 모두 있다 | `thread_siblings_list` 로 묶는다 |
| 성능 등급(CPPC)을 쓰지 않는다 | 칩마다 공장에서 매긴 값이라 같은 모델도 순위가 다르다 · 결정성 우선 | 아래 표 |
| 코어 종류 · 캐시 경계 | P/E · big.LITTLE · 여러 CCD · NUMA 플랫폼은 인증 때 규칙을 보강 | 8 코어가 L3 하나 — 해당 없음 |

이 PC 의 CPPC 최고 성능 등급(`/sys/devices/system/cpu/cpuN/acpi_cppc/highest_perf` · 2026-10-03):

| 물리 코어 | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
|---|---|---|---|---|---|---|---|---|
| 등급 | 196 | 202 | 214 | 208 | 220 | 232 | 226 | 232 |

**몇 개를 격리하나** — 코어 수는 주행 SW 의 스레드 구조와 부하가 정한다(ADR-078 Amendment 1 A5): 최소 1 물리 코어(제약 C1~C4 가 맞을 때) · 지금 권고 2 · 버스 주기 · 장치 수 · 알고리즘 부하에 따라 늘어난다 · 최대는 잡무 실부하가 정한다. 같은 절에 주행 SW 의 최소 CPU 요구사항(잠정 물리 4 코어)과 하드웨어 선택 지침(하이브리드 코어는 피한다 · SMT 는 구매 기준 아님 · 불변 TSC · BIOS 노출 항목 필수)이 있다.

규칙 검증(가짜 토폴로지 · 2026-10-03): 형제 (n, n+8) 16 CPU → `6-7,14-15` · 형제 (n, n+1) 16 CPU → `12-15` · SMT 끔 8 CPU → `6-7` — 셋 다 마지막 두 물리 코어. 격리 7 코어 요청은 「CPU 0 코어 말고 잡무 코어가 남지 않는다」로 거절.

`probe-runtime` 은 실시간 스레드 셋을 **실시간 주 코어(R)의 첫 스레드 = 가장 작은 격리 CPU** 하나에 고정한다 — 코드에는 번호가 없다. 이 PC 에서는 CPU 6. R 의 형제(14)와 버스 코어(7 · 15)는 비어 있다. 형제에 실시간 스레드를 함께 올려도 되는지는 격리 측정(격리 CPU 넷을 동시에 잰 값)으로 판정한다.

### 6-2. 원인 추적 · 튜닝

**첫 일 — 부하 중 모든 CPU 가 동시에 멈추는 사건(§5)의 원인 찾기.**

| 도구 | 보는 것 |
|---|---|
| `hwlat` 트레이서 | 커널이 볼 수 없는 정지(펌웨어 · SMI · 하드웨어) — 여기서 잡히면 BIOS · 펌웨어 쪽 |
| `osnoise` · `timerlat` 트레이서(`rtla`) | 커널 안에서 실시간 스레드를 막은 것(IRQ · 소프트 IRQ · 다른 스레드)과 그 순간의 스택 |
| `cyclictest --breaktrace` | 문턱을 넘는 순간 추적을 멈춰 그 직전 사건을 남긴다 |
| 부하 나눠 걸기 | `stress-ng` 의 CPU · 메모리 · 디스크 · 소켓을 하나씩 — 어느 부하에서 생기는지 |

추적 스크립트 = [`deploy/rt-target/trace-latency.sh`](../../deploy/rt-target/trace-latency.sh) — tracefs 를 쓰므로 `sudo` 로 돈다. 단계마다 10 분(인자로 바꾼다) · 최대 40 분. ②③ 은 §5 의 `cyclictest` 측정과 **같은 조건**(주기 1 ms · `SCHED_FIFO` 95 · 모든 CPU · 같은 부하 · `cpu_dma_latency` 건드리지 않음)이라 숫자를 나란히 놓을 수 있고, 지연을 IRQ 몫과 스레드 몫으로 나눠 보여 준다(Master: 앞의 10 분 측정과 이어지게).

| 단계 | 도구 · 조건 | 보는 것 |
|---|---|---|
| ① | `rtla hwnoise` · 무부하 | 커널이 못 보는 정지(펌웨어 · SMI · 하드웨어) |
| ② | `rtla timerlat hist` · 무부하 | §5 무부하와 대조 |
| ③ | `rtla timerlat hist` · 부하 | §5 부하 두 번과 대조 |
| ④ | `rtla timerlat top -a <문턱>` · 부하 | 문턱(기본 300 µs)을 넘는 첫 사건에서 멈추고 원인(IRQ · 스레드 · 스택)을 적는다 — 일찍 잡히면 일찍 끝난다 |

```powershell
ssh -t rtpc "sudo bash ~/src/dot-probe/deploy/rt-target/trace-latency.sh ~/src/dot-probe-records/rt-baseline/<날짜>-trace [단계 길이 10m] [문턱 300] [단계 1,2,3,4]"
```

요약 파서 = [`deploy/rt-target/summarize-timerlat.py`](../../deploy/rt-target/summarize-timerlat.py). `rtla` 7.0 은 기본으로 사용자 공간 스레드를 쓰므로 표의 「깨어남」 열은 `Usr`(사용자 공간으로 돌아온 시각 — `cyclictest` 가 재는 것과 같다)다. 첫 실행은 파서가 출력 끝의 전체 합계(`ALL:`)를 CPU 값으로 읽다 멈췄다 — 고친 뒤 ③④ 만 다시 돌렸다(마지막 인자 `3,4`).

**추적 결과 (2026-10-03 10:13~10:45 · 튜닝 전 · 포인터 넘기지 않음).** 원자료 = PC 의 `~/src/dot-probe-records/rt-baseline/2026-10-03-trace/`(`timerlat_trace.txt` 44 MB 포함).

| 단계 | 결과 |
|---|---|
| ① 하드웨어 노이즈 · 무부하 | CPU 별 최대 단일 노이즈 8~17 µs · NMI CPU 마다 약 53 회(10 초에 한 번 — 커널 정지 감시로 보인다). **커널 밖(펌웨어 · SMI)의 ms 단위 정지는 없다** |
| ② timerlat · 무부하 | 깨어남 99.9 % 8~11 µs · 최대 31~54 µs · IRQ 최대 10~22 µs — `cyclictest` 무부하(최대 23~55 µs)와 같은 크기. 두 도구의 숫자가 이어진다 |
| ③ timerlat · 부하 | 깨어남 99.9 % 19~21 µs(CPU 7 만 37) · 최대 50~83 µs · **CPU 7 = 867 µs, 그중 IRQ 지연이 858 µs** |
| ④ 원인 · 부하 | 시작 6 초 만에 CPU 14 에서 **타이머 인터럽트 자체가 1445 µs 늦었다**(IRQ 지연 100 %). 그 CPU 에서 돌던 것 = `stress-ng-vm` 이 `madvise(MADV_PAGEOUT)` → 메모리 회수 → **스왑 쓰기**(`/swap.img` — 메인 NVMe) → NVMe 드라이버의 명령 제출(`nvme_submit_cmds` → `rt_spin_unlock` 에서 인터럽트가 들어왔다). 추적에서도 직전 사건(…320168)과 다음 사건(…322387) 사이 2.2 ms 가 비어 있다 |

**읽기.**
- 한 CPU 만 수 ms 멈추던 사건(§5 Deskflow 끈 측정의 CPU 7 · 13)은 **실시간 스레드가 늦게 깨어난 것이 아니라 그 CPU 의 인터럽트가 늦게 들어온 것**이다(③ 의 IRQ 최대 ≈ 깨어남 최대).
- 원인 경로 = 다른 프로세스가 **같은 CPU 에서** 스왑을 NVMe 로 쓰는 커널 경로. 부하 도구의 `--vm` 이 일부러 페이지를 내보내 이 경로를 탔다 — 실물에서는 메모리가 모자라 스왑이 돌 때 같은 일이 생긴다.
- 그러므로 손댈 곳은 둘이다 — ⓐ **실시간 CPU 에 다른 프로세스를 올리지 않는다**(격리 — 이 경로가 실시간 CPU 위에서 돌 일이 없어진다) ⓑ **로봇 PC 의 스왑 정책**.
- ⚠ **재해석 (같은 날 저녁 · §6-5).** ④ 의 2.2 ms 공백은 커널 밖 정지(SMI)의 모양이다 — 디스크 스왑을 없앤 뒤에도 같은 크기의 정지가 모든 CPU 에 함께 났고, 그 초에 SMI 가 들어왔다. 스왑 → NVMe 경로는 원인이 아니라 그 순간 그 CPU 에서 돌던 코드였을 가능성이 크다. 격리 · 스왑 정책은 각자의 이유(실시간 CPU 비우기 · SSD 수명 · 메모리 부족을 경보로)로 그대로 유지한다.

| 대상 | 후보 | 메모 |
|---|---|---|
| BIOS | Global C-state 제어 · CPPC · 터보(Core Performance Boost) · SMT · 내장 GPU UMA 크기 | 미니 PC BIOS 는 메뉴를 숨기는 경우가 많다 — 있는 항목부터 기록 |
| 부트 인자 | `isolcpus` · `nohz_full` · `rcu_nocbs` · `irqaffinity` · `processor.max_cstate` 계열 | 격리 코어 후보 = 물리 코어 6 · 7(논리 6 · 14 · 7 · 15) — §0-2 |
| 클럭 | `performance` 정책 · EPP | 격리 코어만 고정할지 전체를 고정할지 |
| IRQ | `irqbalance` 를 격리 코어에서 빼기 | NVMe · 무선(`mt7921e`) IRQ 를 격리 코어 밖으로 |
| 무선 | 전원 절약(`iw dev wlp3s0 set power_save off` · NetworkManager `wifi.powersave`) | 지연 측정과 별개로, 관제 통신의 응답 지연 · 끊김에 영향 — 로봇 현장 설정과 같은 값을 쓴다 |

`probe-runtime` 은 실시간 스레드의 CPU 기본값을 커널 격리 CPU(`isolcpus`)에서 가져온다(TASK-195 P2).

**현장 로봇의 모델은 `[realtime] mode = "required"` 를 쓴다** — 실시간 커널이 아니거나 설정이 하나라도 거부되면 시작하지 않는다. 기본값 `auto` 는 개발 · 시뮬레이션용이라 실시간 없이 경고 한 줄로 돈다. 로봇 설치 점검 `CERTIFY_MODEL=<설치 모델> certify.sh <out> --quick` 은 `required` 가 아닌 모델을 측정 전에 거절한다.

### 6-3. 격리 적용 ✅

스크립트 = [`deploy/rt-target/setup-2-isolate.sh`](../../deploy/rt-target/setup-2-isolate.sh). `rt-cpus.py` 의 답으로 부트 인자를 만들어 `/etc/default/grub.d/90-probe-realtime.cfg` 에 둔다(배포판의 `/etc/default/grub` 는 건드리지 않는다) → `update-grub`.

```powershell
ssh -t rtpc "sudo bash ~/src/dot-probe/deploy/rt-target/setup-2-isolate.sh"
ssh -t rtpc "sudo reboot"
```

| 부트 인자 | 하는 일 |
|---|---|
| `isolcpus=managed_irq,domain,<격리>` | 스케줄러가 다른 작업을 옮겨 오지 않는다 · 드라이버가 관리하는 인터럽트도 오지 않는다 |
| `nohz_full=<격리>` | 작업이 하나뿐일 때 주기 틱을 끈다 |
| `rcu_nocbs=<격리>` | RCU 콜백을 잡무 CPU 에서 처리한다 |
| `irqaffinity=<잡무>` | 그 밖의 인터럽트 기본 배정을 잡무 CPU 로 |

확인: `cat /sys/devices/system/cpu/isolated /sys/devices/system/cpu/nohz_full /proc/irq/default_smp_affinity`. 측정은 `measure-latency.sh` · `trace-latency.sh` 를 그대로 다시 돌린다 — 부하는 기본 배정이라 격리 CPU 에 올라가지 않고, 요약 표의 `iso` 열이 격리 CPU 를 `rt` 로 표시한다.

**실측 (2026-10-03 11:50 재부팅).** `isolated` = `6-7,14-15` · `nohz_full` = `6-7,14-15` · IRQ 기본 배정 `3f3f`(CPU 0~5 · 8~13) · RT 커널 유지. 관찰: NVMe 의 CPU 별 큐 인터럽트(`nvme*q11` · `q12`)는 격리 CPU 15 에 남는다 — 드라이버가 CPU 마다 큐를 두는 구조라, 그 CPU 에서 디스크 I/O 를 내지 않으면 울리지 않는다. 격리 측정에서 늘지 않았다(아래).

⚠ **격리 뒤에는 로그인 셸이 잡무 CPU 에서만 돈다**(PID 1 의 허용 CPU = `0-5,8-13`). 그래서 `cyclictest --smp` 는 격리 CPU 를 조용히 빼고 12 CPU 만 쟀다 — `measure-latency.sh` 는 이제 `taskset -c <온라인 전부>` 로 띄우고, 요약은 열을 실제 CPU 번호로 옮기며 열 수가 다르면 거절한다.

**격리 측정 (2026-10-03 18:11 · 무부하 10 분 + 부하 10 분 · 데스크톱 켬 · 측정 중 접속 없음).** 원자료 = `~/src/dot-probe-records/rt-baseline/2026-10-03-isolated-2/`. CPU 마다 약 60 만 표본.

| CPU | 역할 | 무부하 최대 | 부하 99.9 % | 부하 최대 | 부하 100 µs 초과 |
|---|---|---|---|---|---|
| 6 | R | 42 µs | 25 µs | 75 µs | 0 |
| 14 | R 의 형제 | 82 µs | 21 µs | 58 µs | 0 |
| 7 | B | 42 µs | 38 µs | 112 µs | 7 |
| 15 | B 의 형제 | 45 µs | 50 µs | 124 µs | 20 |
| 잡무 12 | H0 · H | 21~53 µs | 14~20 µs | 41~67 µs | 0 |

- 이 10 분에는 동시 정지가 없었고, 격리 넷 모두 안전 예산의 1/4 안이었다. 튜닝 전 부하 최대 977~2095 µs · 단일 CPU 4.3 ms 와 대비.
- 물리 코어 7(B 쌍)만 꼬리가 길다 — 무부하에 SSH 로그인을 30 초마다 넣은 5 분에서도 다시 보였다(100 µs 초과 4 · 1). 격리 CPU 의 NVMe 큐 인터럽트는 측정 전후 늘지 않았고 LOC · RES · CAL · TLB 도 넷이 비슷 — 원인 미상. B 코어를 배정할 때(P7) 다시 본다.
- 같은 날 다른 측정(1 차 17:48 무부하 · 아래 조용한 측정의 부하 30 분)에는 모든 CPU 가 동시에 1~1.6 ms 멈추는 사건이 2~3 회씩 있었다 — 원인은 §6-5.

### 6-4. 메모리 정책 적용 ✅

스크립트 = [`deploy/rt-target/setup-3-memory.sh`](../../deploy/rt-target/setup-3-memory.sh) — 재부팅 없이 적용된다. 디스크 스왑을 끄고(`/etc/fstab` 의 스왑 줄을 주석으로 · `/swap.img` 삭제) zram 을 켠다(`systemd-zram-generator` · 메모리의 1/4 · 상한 4 GiB · zstd). 격리 측정 뒤에 적용해서, 격리와 메모리 정책의 효과를 따로 본다.

**조용한 측정.** 측정 조건을 로봇에 가깝게 하려고 [`quiet-for-measure.sh`](../../deploy/rt-target/quiet-for-measure.sh)(sudo)로 데스크톱 · 백그라운드 서비스 · 타이머를 재부팅 전까지 멈추고 잰다 — 남는 것 = SSH · 무선 · 시간 동기화 · 로그 등 서비스 15 개. 무선 비밀번호가 시스템에 저장돼 있어야 데스크톱 없이 다시 붙는다(`nmcli` 의 `psk-flags` 0). 같은 스크립트가 측정 사용자의 perf 계수(SMI)를 허용한다.

**실측 (2026-10-03 · 무부하 10 분 + 부하 30 분 · 조용한 상태 · 측정 중 접속 없음).** 원자료 = `~/src/dot-probe-records/rt-baseline/2026-10-03-isolated-quiet/`(적용 전) · `-memory-quiet/`(적용 뒤).

| 조건 | 무부하 최대 | 부하 99.9 % | 부하 최대 | 부하 500 µs 초과 | 부하 중 SMI · 스왑 쓰기 |
|---|---|---|---|---|---|
| 적용 전 (디스크 스왑 8 GB) | 32~72 µs | 14~19 µs | **1.28~1.58 ms — 16 CPU 모두** | CPU 마다 2~3 | (계수 전) · 부팅 뒤 약 13.5 GB 가 디스크로 |
| 적용 뒤 (zram 4 GiB) | 34~82 µs | 15~19 µs | **0.77~1.6 ms — 16 CPU 모두** | CPU 마다 2~3 | CPU 마다 **5** · 131 만 페이지 전부 zram |

- 메모리 정책은 적용됐다(zram0 4 GiB 우선순위 100 · `/swap.img` 없음 · PSI memory full 누적 3 µs). 무부하 구간의 SMI 는 0.
- 디스크 스왑 없이도 동시 정지가 그대로 → 스왑 → NVMe 는 원인이 아니다. 부하 중에만 들어온 SMI 가 남은 후보 → §6-5.
- 부하 도구의 디스크 쓰기(`--hdd 2`)가 빌드 디스크에 약 375 MB/s 를 썼다 — 16:14 재부팅 뒤 `/data/build` 2,475 GB. 정지 원인과 무관해 `watch-stalls.sh` 는 기본으로 빼고(`load+disk` 로만), `measure-latency.sh` 도 쓰기량을 낮춘다(📋).

### 6-5. SMI — 모든 CPU 가 함께 멈추는 원인 🔍

SMI(System Management Interrupt) = 펌웨어가 모든 코어를 동시에 멈추고 SMM 에서 자기 코드를 도는 인터럽트. 커널은 그 시간을 보지도 막지도 못한다 — 격리 · 실시간 우선순위로 피할 수 없고, BIOS 설정 · 펌웨어 판으로만 줄인다(그래서 A1 의 인증 단위에 BIOS 가 들어간다). AMD 는 `ls_smi_rx`, Intel 은 `msr/smi/` 로 센다(perf · `perf_event_paranoid` ≤ 0).

스크립트 = [`deploy/rt-target/watch-stalls.sh`](../../deploy/rt-target/watch-stalls.sh) — 마지막 격리 CPU 의 바쁜 루프가 문턱(기본 300 µs)을 넘는 시계 공백을 단조 시계 시각과 함께 적고, SMI 를 첫 잡무 CPU 에서 1 초마다 센다(SMI 는 모든 CPU 가 받으므로 한 CPU 로 충분 · 격리 CPU 에 인터럽트를 보내지 않는다). 온도(`k10temp` — ACPI 는 펌웨어로 들어갈 수 있어 읽지 않는다) · 그 CPU 의 클럭은 10 초마다. 나머지 CPU 에 `cyclictest` 를 함께 돌린다. 정지 · SMI 초 · 온도는 모두 단조 시계(`CLOCK_MONOTONIC` — perf `-I` 의 상대 시각도 이 시계)로 대조하고, 요약에 찍는 시각만 시작 때 함께 읽은 벽시계로 환산한다 — 측정 중 NTP 가 벽시계를 옮겨도 대조가 갈라지지 않는다(리뷰 001 R8). 「500 µs 초과」 표본 수에는 히스토그램 범위(2,000 µs) 밖의 overflow 를 더한다(R7).

| 시각 (2026-10-03) | 조건 | 결과 |
|---|---|---|
| 20:29 · 30 분 | 부하(디스크 쓰기 포함) · `cyclictest` 없음 | 정지 0 · SMI 0 · Tctl 5 분 만에 91 °C, 이후 92~95 °C |
| 21:11 · 30 분 | 부하(디스크 쓰기 없음) · `cyclictest` 15 CPU | **21:22:23 한 초에 SMI 5 회 · 같은 초에 정지 2297 · 929 · 1479 µs** · `cyclictest` 15 CPU 모두 최대 1.3~2.3 ms · 그때 85 °C · 4.57 GHz(최고 88 °C) · 그 밖의 초에는 SMI 0 |
| 22:13 · 30 분 | 같은 조건 · **BIOS TPM Support Disabled**(재부팅 직후) | **SMI 0 · 정지 0 · `cyclictest` 최대 35~100 µs** · 42~88 °C · 3.50~4.67 GHz |

- **원인 = SMI 묶음.** 30 분에 한 번쯤, 1 초 안에 5 회, 회당 1~2.3 ms. 온도 · 스로틀링이 아니다(95 °C 로 30 분 버틴 측정에서 SMI 0 · 사건 때 85 °C).
- 무엇이 SMI 를 부르는지는 미정. 후보 1 = **AMD fTPM** — 켜져 있고 커널 난수 발생기가 그것을 쓴다(`/sys/class/misc/hw_random/rng_current` = `tpm-rng-0`). AMD fTPM 은 펌웨어 플래시 접근 동안 시스템이 멈추는 문제가 알려진 이력이 있다. 그 밖의 후보 = 팬 제어(EC) · 전원 관리 · USB 레거시 지원.
- **TPM 을 끄자 SMI 가 사라졌다.** 같은 조건의 앞선 세 번(조용한 상태 · 메모리 정책 · 시각 대조)은 모두 30 분 안에 사건이 있었다. 정황 = 커널이 TPM 을 난수 발생기로 주기적으로 읽고, 이 보드에서는 fTPM 명령 처리가 SMI 를 거친다. 30 분에 한 번 꼴인 사건이라 30 분 0 회는 아직 우연일 수 있다(약 1/3) → **확정 시험 = 같은 조건 2 시간**(📋 다음).
- 확정되면 결정할 것: TPM 을 BIOS 에서 끄기 vs BIOS 는 켜 두고 리눅스가 TPM 을 난수 발생기로 쓰지 않게 막기(보안 부팅 · 디스크 암호화에 TPM 을 쓸 여지가 남는다) — Master 결정 · 로봇 설치 스크립트로.
  - ✅ 확정(2026-10-05 · SMI 0 누적 145 분) → **이 PC 는 BIOS 끔**(#248). **설치 규칙으로는 쓰지 않는다**(#249 Master) — TPM 켬 / 끔의 SMI · 지터를 플랫폼마다 재고 그 결과로 정한다(§0-4 머리말).
- 다음 BIOS 후보(TPM 이 아니었을 때) = 팬 모드(자동 → 고정) → BIOS Hot-Plug Support → 전원 모드.

### 6-6. 시험이 끝나면 — 정리와 재부팅 ✅

측정이 끝나면 PC 를 측정 전 상태로 돌려놓는다. 조용한 상태(`quiet-for-measure.sh`)는 데스크톱을 끄고 perf 계수를 열어 둔 채라 그대로 두면 다음 사용자가 화면 없이 PC 를 만나고, 시험용 작업 사본 · 복사본이 다음 동기화와 섞인다.

| 할 일 | 명령(Windows PowerShell) | 남기는 것 |
|---|---|---|
| 남은 측정 프로세스 확인 | `ssh rtpc 'pgrep -a -f "cyclictest\|stress-ng\|perf \|watch-stalls\|measure-latency"'` — 아무것도 안 찍혀야 한다 | — |
| 홈에 복사한 스크립트 지우기 · 작업 사본을 `develop` 으로 · 끝난 시험 브랜치 지우기 | `ssh rtpc "rm ~/<복사한 스크립트>.sh; cd ~/src/dot-probe && git checkout develop && git branch -D pulse/<끝난 작업>"` | 진행 중인 `pulse/*` 브랜치 |
| 격리 해제 · 재부팅 — 조용한 상태 · perf 허용도 함께 풀린다 | `ssh -t rtpc "mkdir -p ~/src/dot-probe-temp && sudo -v && sudo bash ~/src/dot-probe/deploy/rt-target/setup-2-unisolate.sh > ~/src/dot-probe-temp/unisolate.log 2>&1; cat ~/src/dot-probe-temp/unisolate.log; grep -q '^Done' ~/src/dot-probe-temp/unisolate.log && sudo reboot"` | — |
| 확인 | `ssh rtpc 'systemctl is-active display-manager; cat /proc/sys/kernel/perf_event_paranoid; uname -r; cat /sys/devices/system/cpu/isolated; swapon --show'` — `active` · `4` · `*-realtime` · (빈 줄) · `zram0` | — |

**평소 = 격리 해제 · 측정 · 인증 때만 격리**(Master 2026-10-25 — 측정이 없는 동안 RT PC 는 빌드 · 게이트 · 개발에 16 CPU 를 다 쓴다). 측정 전에 §6-3 의 `setup-2-isolate.sh` + 재부팅으로 되돌리고, 끝나면 위 표대로 푼다. 잊어도 잘못된 기록은 남지 않는다 — `certify.sh` 는 격리 CPU 가 없으면 거절한다. 격리가 없으면 주행 서버는 실시간 스레드를 고정하지 않고 돈다(`auto`). 2026-10-25 해제 확인: `isolated` · `nohz_full` 빔 · IRQ 기본 배정 `ffff` · RT 커널 유지 · `nproc` 16.

- **남기는 것**: `~/src/dot-probe-records/rt-baseline/`(판정의 원자료 — §0-4 · §6 표의 근거) · `/data/build/target`(빌드 캐시 · 시험 잔여물 아님).
- sudo 가 필요한 명령(격리 · 재부팅)은 Master 가 실행하고, AI 는 읽기로 확인한다. 일반 사용자 권한의 정리(작업 파일 옮기기 · 지우기)는 AI 가 한다.

**실측 (2026-10-05 19:43 재부팅).** 복사본 스크립트 2 개 삭제 · 작업 사본 `develop` · `pulse/task-195` 삭제 → 확인: 데스크톱 `active` · paranoid `4` · `7.0.0-38-realtime` · 격리 `6-7,14-15` · zram 4 G · TPM 장치 없음 · 실패한 서비스 없음.

### 6-7. 주행 중 측정과 무부하 응답 (2026-12-27) 🔍

**측정 방법.** RT PC 의 release `robot-serve`(`d23df555d` · 모델 = `deploy/robot-sim/handover-reboot.toml` + `[realtime] mode = "required"`)를 Windows 의 관제 스택(`run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -FirstRobotOutside`)에 `ssh -R 1883 -R 8443` 으로 붙이고, 대역이 있는 짐(`drill-drum` · 태그 `drill-liquid` 0.35 – 0.55 m/s)과 `drill-pallet`(대역 없음)의 주문을 번갈아 냈다. 가상 장치 둘(`battery_main` · `pio`)뿐이라 장치 다섯인 인증 모델의 수치와 바로 견주지 않는다. 실물 모터 · 스캐너는 들어 있지 않다.

**부하가 있을 때 = 합격.** 부하 = `load.sh`(인증과 같음). 주행 · 도크에서 나옴 · 짐을 싣고 내림이 모두 들었다.

| 기록 | 길이 | 도크에서 나옴 | 넘침 | 안전 p99 / 최대 µs (예산 500) | 제어 p99 / 최대 µs (예산 1 000) | C1 |
|---|---|---|---|---|---|---|
| `drive-load-1` | 300 s | 9 | 0 | 88 / 165 | 108 / 225 | 0.93 % |
| `drive-load-3` | 330 s | 8 | 0 | 80 / 140 | 108 / 160 | 0.80 % |

**부하가 없으면 예산을 넘는다.** 넘침(주기를 놓침)은 모든 판에서 0 이다. 각 판 160 s · 도크에서 4 번 나옴 · 조건마다 한 번 · 전력 = `amdgpu` 센서의 `power1_average` 평균(칩 전체로 보는 값 · 벽 전력 아님).

| 기록 | 깨워 둔 것 | 안전 p99 / 최대 µs | 제어 p99 / 최대 µs | CPU 6 이 머문 상태 | 전력 | CPU 온도 |
|---|---|---|---|---|---|---|
| `drive-idle-asis` | 없음 | 432 / **786** | 768 / **1 075** | C3 98 % | 6.6 W | 42 °C |
| `drive-idle-cores` | 격리 CPU 넷을 C2 까지만(20 µs) | 496 / **799** | 704 / **1 075** | C2 98 % · C3 0 | 6.5 W | 38 °C |
| `drive-idle-busy1` | 잡무 CPU 5 하나를 계속 돌림 | 200 / 227 | 208 / 277 | C3 99 % | 12.0 W | 51 °C |
| `drive-idle-busy1-cores` | 위의 둘 다 | 208 / 230 | 208 / 236 | C2 99 % | 12.0 W | 51 °C |
| `drive-idle-awake2` | 모든 CPU(`/dev/cpu_dma_latency` = 0) | 13 / 15 | 14 / 21 | 절전 없음 | 30.8 W | 54 °C · 오르는 중 |

전력 30.8 W 와 온도는 같은 조건의 앞 판 `drive-idle-awake` 에서 쟀다. 그 판은 로봇이 제한보다 약 1 초 먼저 떠서 응답 최대를 판정에 쓰지 않는다.

**읽기.**
- 원인은 절전이다. 그러나 **실시간 CPU 자신의 C3 가 아니다** — 격리 CPU 의 C3 를 0 으로 만들어도 그대로였고, C3 를 그대로 두고 잡무 CPU 하나만 깨워도 예산 안에 들었다.
- 그래서 **모든 CPU 가 함께 쉴 때 칩 전체가 잠드는 것**으로 본다(추정 — 칩 수준의 상태를 직접 본 것은 아니다). 부하 판이 좋은 것도 이것으로 설명된다.
- 이번 코드에서 생긴 것이 아니다. `2026-10-10-full` · `full2` 의 무부하 단계도 안전 최대 943 · 1 281 µs 였다. `certify-report.py` 는 부하 판만 판정하고 `--quick` 은 무부하 판을 돌리지도 않아 드러나지 않았다.

**고침 제안(다음 묶음 · 아직 구현 안 함).**
1. `robot-serve` 가 도는 동안 `/dev/cpu_dma_latency` 를 쥔다. 프로그램이 끝나거나 죽으면 커널이 저절로 풀고, 로봇이 안 돌 때는 전력을 쓰지 않는다. `mode = "required"` 에서 쥐지 못하면 시작하지 않는다. 장치 파일이 root 전용이라 설치 절차(`setup-1-root.sh`)가 udev 규칙으로 `realtime` 그룹에 권한을 준다.
2. 쥐는 값은 **20 µs 를 먼저 잰다**(모든 CPU 가 C2 까지만 · 응답과 전력 모두 미측정). 모자라면 잡무 CPU 하나를 깨워 두는 방법(+5.4 W · 예산 안 확인됨)으로 간다. 값 0 은 +24 W 라 쓰지 않는다.
3. `certify-report.py` 가 무부하 판도 C2 예산으로 판정하고, `certify.sh --quick` 도 무부하 판을 돌린다.

원자료 · 스크립트 = RT PC `~/src/dot-probe-records/rt-cert/2026-12-27-drive-*`(도구와 전력 기록 = `2026-12-27-drive-tools/`).

---

## 7. 소스 배치와 동기화 ✅

| 무엇 | 어디 |
|---|---|
| 소스 (작업 사본) | `~/src/dot-probe` — 메인 디스크 |
| 빌드 산출물 | `/data/build/target` — `CARGO_TARGET_DIR` 로 지정 · `/data/build` 에는 빌드 산출물만(RT PC = Pulse 전용 · #277 — 메인 게이트는 WSL 클론 = `dev_environment_guide.md` §3-3 · 옛 메인 게이트 사본 `gate` · `gate-target` 은 #515 에 정리) |
| 보존할 기록 · 도구 | **`~/src/dot-probe-records`**(Master 2026-10-25 · 지우지 않는다) — 측정 · 인증 원자료(`rt-baseline/` · `rt-cert/` — 이 PC 에만 있다) · 게이트 스크립트(`bin/pulse-gate.sh` · 옛 메인 게이트용 `bin/gate-run.sh` 는 없어진 `/data/build/gate` 를 써서 쓰지 않는다) |
| 일회용 파일 | **`~/src/dot-probe-temp`**(Master 2026-10-25 · 폴더째 지워도 된다) — 게이트 로그 · 임시 하네스 · 일회용 출력. 게이트 스크립트가 로그 폴더를 다시 만든다 |
| 로봇 PC 데이터 (SQLite · InfluxDB) | `/data/db` 아래 |
| Rust 도구 | `~/.cargo` · `~/.rustup` — rustup 이 `rust-toolchain.toml` 의 판을 설치 |

홈 · `/data/build` · `/data/db` 에 작업 파일을 두지 않는다(두 `/data` 는 각각 별도 SSD 로 빌드 산출물 · DB 데이터 자리 — §0-1). 배치 = 두 폴더의 `README.md`.

### 7-1. 동기화 (Master 승인 2026-10-03)

**편집은 Windows 한 곳에서만 한다. PC 의 작업 사본은 받아서 빌드 · 실행 · 측정만 한다.** 코드는 Windows → PC 한 방향으로만 흐른다.

**Windows 저장소에서 PC 로 SSH 를 통해 직접 `git push` 한다**(GitHub 을 거치지 않는다).

| 이유 | 설명 |
|---|---|
| 아직 GitHub 에 올리지 않은 커밋도 시험할 수 있다 | 슬라이스 푸시는 세션 끝에 한 번(CLAUDE.md §CI 실행 정책) — 그 사이 실시간 드릴을 돌리려면 GitHub 을 거치지 않는 길이 필요하다 |
| CI 분을 쓰지 않는다 | PC 로 미는 것은 GitHub 푸시가 아니다 |
| PC 에 GitHub 자격 증명이 없어도 된다 | 비공개 저장소 접근 키를 PC 에 둘 필요가 없다 |

PC 쪽 준비(한 번):

```bash
mkdir -p ~/src/dot-probe && cd ~/src/dot-probe
git init -b develop
git config receive.denyCurrentBranch updateInstead   # 받은 커밋으로 작업 사본을 바로 갱신
```

Windows 쪽(한 번):

```bash
git remote add rtpc rtpc:src/dot-probe
```

평소:

```bash
git push rtpc develop            # 커밋된 것
```

- `updateInstead` 는 PC 작업 사본이 깨끗할 때만 갱신한다 — PC 에서 파일을 고치지 않는다는 규칙이 이것을 지킨다. 실험으로 고쳤다면 `git -C ~/src/dot-probe checkout -- .` 로 되돌린 뒤 다시 민다.
- 커밋하지 않은 변경을 시험해야 할 때는 임시 커밋 객체를 별도 브랜치로 민다: `git push rtpc $(git stash create):refs/heads/rt-wip` → PC 에서 `git checkout --detach rt-wip`. 끝나면 `git checkout develop`.
- 원격 디버깅(VSCode Remote-SSH)으로 PC 의 작업 사본을 열어도 **중단점 · 실행만** 하고 편집하지 않는다.
- **예외 — PC 에서 Claude Code 를 직접 켤 때**(Master: 필요하면 허용). 그 세션은 PC 의 작업 사본을 고치므로, 그동안은 PC 가 편집 자리가 된다. 이때는 PC 에서 커밋하고 Windows 로 가져온다(Windows 에서 `git fetch rtpc` → 병합). 작업 사본이 더러운 동안 Windows 의 `git push rtpc` 는 `updateInstead` 가 거절하므로 서로 덮어쓰지 않는다. GitHub 으로 직접 밀려면 PC 에 GitHub 자격 증명이 따로 필요하다.

**실측 (2026-10-03).** PC 저장소 생성 → `git remote add rtpc rtpc:src/dot-probe` → `git push rtpc develop` 한 번에 작업 사본까지 갱신(`.git` 20 MB).

---

## 8. 개발 도구 ⏳

- rustup — PC 에서 일반 사용자로(관리자 권한 불필요). 툴체인은 저장소의 `rust-toolchain.toml` 이 정하므로 기본 툴체인은 두지 않는다:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none --no-modify-path
```

- `~/.profile` 끝에 — 빌드 산출물을 빌드 디스크로 · cargo 경로:

```bash
export CARGO_TARGET_DIR=/data/build/target
. "$HOME/.cargo/env"
```

- 저장소에서 첫 `cargo` 실행이 1.96.0 + rustfmt + clippy 를 설치한다(실측 2026-10-03: `rustc 1.96.0`).
- ⚠ `ssh rtpc '<명령>'` 처럼 명령을 바로 넘기면 `~/.profile` 을 읽지 않는다(로그인 셸이 아니다) — `cargo` 를 못 찾거나 산출물이 `target/` 으로 간다. **`ssh rtpc 'bash -lc "<명령>"'`** 로 부른다.
- 원격 디버깅: VSCode Remote-SSH + CodeLLDB(또는 gdb).
- 설치 뒤 게이트: `cargo test -p probe-runtime` · 실시간 드릴(`--ignored` — `deploy/README.md` §Execution tier 와 같은 명령)이 **RT 커널 위에서** 실시간 기본값을 켠 채 통과.

**실측 (2026-10-03 · RT 커널 · 튜닝 전).** `cargo test -p probe-runtime` 152 통과 · 2 무시. 실시간 드릴(`--ignored`) 둘 다 통과 — `a_thread_takes_fifo_priority_and_pinning`(일반 사용자로 `SCHED_FIFO` + CPU 고정이 먹힌다 = §3 의 `realtime` 그룹 한도가 동작) · `ticks_do_not_drift` 100 tick × 10 ms = **1.00049 s** · 초과 0. 같은 드릴이 Docker(WSL2 커널)에서는 1.00008~1.0001 s 였다 — 이 드릴의 스레드는 일반 우선순위라 클럭 `powersave` · 깊은 C-state 에서 깨어나는 시간이 더해진 것으로 본다. 튜닝(§6) 뒤 다시 잰다.

---

## 9. 함정 모음

| 증상 | 원인 | 해결 |
|---|---|---|
| 키를 등록했는데 `Permission denied (publickey,password)` | PowerShell 파이프가 BOM · CR 을 붙였다 | §2-3 |
| 명령 출력을 grep 했는데 안 걸린다 | 로캘이 한국어라 출력 낱말이 한국어 | `LANG=C` |
| 서브 디스크 장치 이름이 바뀌었다 | NVMe 열거 순서는 부팅마다 다르다 — 첫 재부팅에서 실제로 바뀌었다(§4) | 설정은 UUID 로 · 스크립트 인자의 장치 이름은 **실행하는 그 부팅에서** `lsblk` 로 다시 본다 |
| `ssh rtpc 'cargo …'` 가 `cargo` 를 못 찾는다 · 산출물이 엉뚱한 곳에 | 명령을 바로 넘긴 SSH 는 `~/.profile` 을 읽지 않는다 | `bash -lc "…"` (§8) |
| `ssh <호스트>.local` 이 엉뚱한 곳으로 간다 | 통신사 DNS 가 `.local` 질의에 공인 주소를 돌려준다 | 주소로 붙는다(§2-6) |

---

## 관련 문서

- [ADR-078](../03_design_artifacts/adrs/ADR-078.md) — 주 타겟 · 실시간 규율 · 이 PC 를 마련한 결정(R6)
- [TASK-195](tasks/TASK-195.md) — P5(이 문서) · P6(지연 드릴)
- [`dev_environment_guide.md`](dev_environment_guide.md) — Windows 개발 머신
- `deploy/README.md` §Execution tier — Docker 안의 Linux 빌드 · 드릴(비 RT 커널)
