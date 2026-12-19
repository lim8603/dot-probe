# Real-time target PC scripts

Everything that changes or measures a real-time target PC (Linux + PREEMPT_RT,
[ADR-078](../../.cowork/03_design_artifacts/adrs/ADR-078_Robot_Drive_Server_Targets_Linux_PREEMPT_RT.md))
lives here. The step-by-step guide with the measured results of each platform is
[`rt_target_pc_guide.md`](../../.cowork/04_implementation/rt_target_pc_guide.md).

## Rules

- **No hand edits on a target.** A system change is a script in this folder,
  committed before it runs. A target then holds nothing that the repository
  cannot rebuild.
- **Scripts are idempotent.** Running one twice leaves the machine as running it once.
- **No CPU numbers, no device names in scripts.** Cores come from the topology
  (`rt-cpus.py`), disks from UUIDs. The same script serves every robot of a platform.
- **Every run leaves a record.** Measurements write to an output folder
  (`system.txt` holds the kernel, command line, isolated CPUs and swap at that
  moment); the guide's platform section gets the numbers.

## Order

| Step | Script | As | Reboot | Does |
|---|---|---|---|---|
| 1 | `setup-1-root.sh <build-part> <db-part>` | sudo | yes | data disks, PREEMPT_RT kernel, measuring and build tools, `realtime` group limits |
| 2 | `measure-latency.sh <out> [10m] [idle,load]` | user | — | untuned baseline (cyclictest) |
| 3 | `trace-latency.sh <out> [10m] [300] [1,2,3,4]` | sudo | — | hardware noise, timerlat histograms, cause of the first late wakeup |
| 4 | `setup-2-isolate.sh [cores]` | sudo | yes | isolates the real-time cores on the kernel command line (`setup-2-unisolate.sh` undoes it) |
| 5 | `measure-latency.sh` · `trace-latency.sh` | | — | measure again with isolation |
| 6 | `setup-3-memory.sh` | sudo | no | disk swap off, zram swap |
| 7 | `measure-latency.sh` · `trace-latency.sh` | | — | measure the final configuration |
| 8 | `measure-latency.sh <out> 30m` with the TPM on, then off in the BIOS | user | yes, between | platform check: whether this board's firmware TPM brings SMIs |
| 9 | `setup-5-measure-sudo.sh` | sudo | no | lets the measuring user run a root-owned copy of `trace-latency.sh` without a password, for step 10 |
| 10 | `certify.sh <out> [10m]` | user | — | the platform record: steps 2, 3 and 7 in one run, plus the drive server's own real-time threads, judged (`profile.md`) |

`setup-4-docker.sh` (sudo, a new login after it) is not a step of the record: it installs
Docker and the compose plugin, data on `/data/db`, for the data tier the Linux gate's
suites run against on the target. Stop that tier before any measurement (`certify.sh`
refuses while containers run).

### Certification and installation check

`certify.sh` runs the measurements of a configured target in one go and judges them
into `<out>/profile.md`, for the guide's platform section:

- cyclictest idle and under load, judged as `platform-check.py` judges a run;
- the kernel's tracers, through the root-owned copy `setup-5-measure-sudo.sh` installs
  while it matches the repository (run it again after changing `trace-latency.sh`,
  `summarize-timerlat.py` or `load.sh`),
  otherwise the record says why they were skipped;
- the drive server under the same load (`load.sh`: CPU, memory, sockets and 8 MB/s of
  disk writes), started from `$ROBOT_SERVE` (default
  `/data/build/target/release/robot-serve`, a release build) on
  `virtual_safety_fields.toml` with real time required, reporting each real-time
  thread's ticks (`PROBE_TICK_REPORT`). C1: the threads' worst execution times over
  their periods take at most half a core. C2: the safety thread's worst response
  stays within 500 us and the control thread's within 1 ms;
- the drive server at rest, for how busy the housekeeping CPUs are (shown, not judged).

`CERTIFY_MODEL=<installed model> certify.sh <out> --quick` is a robot's installation
check after the profile is applied: cyclictest and the drive server under load only,
2m30s each, on the model the robot runs. A field robot's model sets `[realtime] mode =
"required"`, so a robot booted without real time refuses to start; the check refuses
a model that does not (no model named, no `[realtime]`, or `auto` · `off`) before it
measures anything (`tests/certify_model.sh`).

It refuses to start while containers run (a gate's data tier loads the housekeeping
CPUs); `CERTIFY_ALLOW_CONTAINERS=1` measures anyway and the record lists them.
Stopped or failing, it stops the step under way (no later phase starts), the drive
server and its load on the way out. A phase length is a whole number of seconds,
minutes or hours (`150s`, `10m`, `1h`), up to a day; anything else is refused before
the first measurement.

### Platform check — TPM on and off

Turning the TPM off in the BIOS is not an installation step: some boards' firmware
TPM brings SMIs that stop every CPU at once, others' does not. Each platform is
measured both ways and the profile records what was found:

1. Quiet the target (`quiet-for-measure.sh`, it also lets perf count SMIs), then
   `measure-latency.sh <out-on> 30m` with the TPM as shipped.
2. Turn the TPM off in the BIOS, reboot, quiet it again, `measure-latency.sh <out-off> 30m`.
3. `python3 platform-check.py <out-on> <out-off>` prints both runs side by side for
   the platform profile: the TPM state each run recorded, worst latency on all and on
   the isolated CPUs, SMIs per CPU and per hour, and a verdict against the budget.

A run that saw no SMI says nothing about a rarer one: make the clean run several times
longer than the gap between the SMIs the other run saw (`watch-stalls.sh` times them).

Run a sudo step from the development machine with `ssh -t <host> "sudo bash ~/src/dot-probe/deploy/rt-target/<script> ..."`.
Measurements must start with no desktop programs open and nothing reaching the
target's desktop (remote keyboard and mouse sharing included). For a quiet run,
`sudo bash quiet-for-measure.sh` first stops the desktop, background services and
timers until the next reboot, which is closer to a headless robot.

## Helpers

| File | Does |
|---|---|
| `quiet-for-measure.sh` | (sudo) stops the desktop, background services and timers until the next reboot |
| `setup-2-unisolate.sh` | (sudo) undoes `setup-2-isolate.sh`: every CPU back in ordinary use after the reboot |
| `rt-cpus.py [cores]` | prints `<isolated> <housekeeping>` CPU lists for the core rule |
| `summarize-timerlat.py <hist> [isolated]` | per-CPU table from an `rtla timerlat hist` file |
| `load.sh` | the measurement load, sourced by `measure-latency.sh`, `trace-latency.sh` and `certify.sh` |
| `platform-check.py <out>[=label] ...` | `measure-latency.sh` runs side by side with a verdict, for the platform profile |
| `certify-report.py <out>` | judges a `certify.sh` run and prints its record (`certify.sh` writes it to `profile.md`) |
| `tests/stop_tool.sh` | checks that a stopped script finishes its cleanup when its tool ignores INT and TERM (any bash, no root) |
| `tests/certify_model.sh` | checks that `certify.sh --quick` refuses an installed model that does not require real time (any bash, no root) |
| `tests/test_certify_report.py` | checks how `certify-report.py` reads rtla's auto analysis (samples in rtla's own format) |
