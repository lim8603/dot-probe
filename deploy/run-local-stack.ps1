# deploy/run-local-stack.ps1 — bring up the 3-process control stack locally
#
# Launches the three shipping server processes against the compose data tier so
# an order goes out and comes back in one real system:
#
#   Solution  (solution-serve)   HTTP 8080  · agent 27420 · fleet-signal 27421
#   Fleet     (fleet-serve)      gRPC 21061 · WebSocket 8081
#   order-sim (order-sim-serve)  HTTP 21071 · gRPC 21081  · peer 21091
#
# The round-trip proven here: order-sim publishes over **mTLS** to the Fleet's
# OrderService (client certificate required), the Fleet admits, mints missions,
# dispatches to its in-process stub robots, and the order reaches Completed. The
# Fleet's Redis event stream (`probe:fleet:events`) carries MissionStarted →
# TaskCompleted and the ledger's copies of each order's OrderReceived and
# OrderStatus reports, which is how you watch it.
#
# TLS is the default: real mTLS across multiple processes is what this stack is for.
# It builds without the `insecure-plaintext` feature and hands each process
# the certs under deploy/certs. Pass -Plaintext for a cert-free dev loop.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Plaintext
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Stop
#
# Solution-driven shape (ADR-070): -SolutionDriven drops
# ORDER_SIM_SCHEDULE so order-sim boots idle. Nothing publishes until a solution
# with both simulators named is started — and stopping that solution takes the
# scenario back. This is the shipping trigger; the default loop keeps the file
# entrance for demos.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Plaintext -SolutionDriven
#
# Restart-recovery drill: with a stack already up, -RestartFleet
# kills only the Fleet mid-flight and relaunches it against the same order
# ledger (Solution + order-sim stay up). The restart banner reports what came
# back (`restart recovery: restored N orders under way ...`) and order-sim, on the
# fleet's new epoch, asks about each order still open instead of writing it off
# (ADR-077 ⑧).
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -RestartFleet
#
# The ledger outlives a full start too: the previous run's unfinished orders are
# restored, and those bound to stub robots (new ids every start) fail once the
# claim window closes and are reported. -ResetLedger empties the local dev
# ledger first (dev database only — it refuses any other).
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -ResetLedger
#
# The same for Solution alone: -RestartSolution kills it and starts it again with the
# environment the stack gave it, the rest running on. A stack started with
# -FleetGrpcPort needs it here too.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -RestartSolution -Plaintext
#
# Conduit MQTT robot mode (ADR-053): -Conduit swaps order-sim for the drive
# simulator `robot-sim-serve` running two virtual robots — each the robot server's
# own robot on virtual devices (ADR-070) — that reach the Fleet only through the
# Fleet's embedded MQTT broker. The Fleet embeds the broker (CONDUIT_MQTT_LISTEN),
# runs 0 stub robots, and tasks the robots from DEMO_PATROL. The broker runs
# **mTLS** by default (the broker requires client certs; the fleet's adapter and
# each robot present one) — add -Plaintext for the cert-free loop. The robots'
# model is deploy/robot-sim/dev-amr.toml; the roster the script writes beside the
# logs says where each starts.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext
#
# An equipment port end to end (ADR-085): -NoPatrol keeps DEMO_PATROL off the
# robots, and -RobotEquipment picks how the simulated equipment at a port behaves
# (normal, stall:N, error:N, silent, misplaced, midway). deploy/seed-protocol-port.ps1 then prepares,
# promotes and starts the solution with the port.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -RobotEquipment error:4
#
# One value goes to every robot; a comma list gives each robot its own in roster
# order, a robot past the list keeping the model's.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -RobotEquipment stall:1,stall:4
#
# A fork at a dock (ADR-094): -Fork makes the first robot, which starts beside the
# demo world's two-level north rack, the fork model deploy/robot-sim/dev-fork.toml;
# the second keeps its conveyor.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -Fork
#
# Any model per robot: -RobotModels names a file under deploy/robot-sim for each
# robot in roster order, commas between; a robot past the list keeps dev-amr.toml.
# A model that names its start in [simulation] starts there, not where the roster
# would put it.
# The charge-end drill (deploy/drills/charge_end_drill.py) runs its two robots so.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -RobotModels dev-amr-charge.toml,dev-amr-charge-hang.toml
#
# and its charge reading run (--run 3) so:
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -RobotModels dev-amr-charge-gauge.toml,dev-amr-charge-gauge.toml
#
# Where each robot starts: -RobotStarts gives x:y in metres per robot in roster
# order, an empty entry keeping the robot's own, so a robot can wait at a node off
# the others' ways from the start. A model that names its start still starts there.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -RobotModels dev-amr-charge.toml,dev-amr-contactor.toml -RobotStarts ",3:20"
#
# An outside roster: -Roster names a roster in robot-sim's own shape, one [[robots]]
# table a robot with its id, model and start (the seed generator writes one for its
# site, TASK-220), and the stack runs those robots instead of the two. It adds the
# fleet's broker, a data folder and each robot's certificate, issuing one under the
# existing CA where it is missing. A relative model is read from the roster's
# folder, else from deploy/robot-sim. A robot's start_soc (its battery's charge at
# start) is kept as written; deploy/drills/roster_start_soc.py writes a copy of a
# roster with one for each robot.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -Roster <roster.toml>
#
# The fleet's install: Solution hands a fleet the live solution of its host's one
# fleet install, and refuses one whose host has two installs in use (two seeds
# promoted on this PC, say) until the fleet names its own. -SwInstanceId names it
# (PROBE_SW_INSTANCE_ID, which a host agent passes on a site); left out, the fleet
# names none and takes the host's one install.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -SwInstanceId <install id>
#
# The fleet's build: the stack runs debug builds, quick to build again while
# working. A run measured for its tick (a baseline of many robots, say) wants
# the fleet as a site runs it: -ReleaseFleet builds and runs target/release's
# fleet-serve, its tick several times quicker than debug's, the rest as before.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -ReleaseFleet
#
# The same for the robots: -ReleaseRobotSim builds and runs target/release's
# robot-sim-serve, so the time the fleet waits on a robot's answer is a
# release robot's, not a debug one's. The two switches go together or alone.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -NoPatrol -ReleaseFleet -ReleaseRobotSim
#
# NOTE on ports (ADR-057): every listener this stack binds now
# sits below every OS's dynamic/ephemeral range — Linux 32768-60999, Windows/macOS
# 49152-65535 — Fleet gRPC 21061, order-sim 21071/21081/21091, Solution agent 27420
# / fleet-signal 27421 — so an outbound source-port steal (WSAEADDRINUSE 10048) or
# a WinNAT/Hyper-V exclusion (WSAEACCES 10013) can never break a bind. These are the
# binaries' own defaults, so this script does not override the order-sim ports.
# Fleet WS 8081 and Solution HTTP 8080 are below the range too.

[CmdletBinding()]
param(
    [switch]$Plaintext,   # cert-free dev loop (insecure-plaintext feature)
    [switch]$NoBuild,     # skip cargo build (use existing target/debug binaries)
    [switch]$ReleaseFleet, # build and run the fleet from target/release, the rest still debug
    [switch]$ReleaseRobotSim, # (with -Conduit) build and run robot-sim from target/release, the rest still debug
    [switch]$Stop,        # kill a stack started by a previous run and exit
    [switch]$RestartFleet, # recovery drill: kill only the Fleet mid-flight and restart it against the same order ledger (Solution + order-sim stay up)
    [switch]$RestartSolution, # kill only the Solution and start it again, the rest staying up
    [switch]$ResetLedger, # full start only: empty the local dev order ledger (probe_fleet on probe-timescale) instead of restoring the previous run's orders
    [switch]$Conduit,     # conduit MQTT robot mode: embedded broker + the drive simulator's two robots, no order-sim
    [switch]$NoPatrol,    # (with -Conduit) no DEMO_PATROL: the robots wait for orders
    [string]$RobotEquipment = "", # (with -Conduit) the simulated equipment at every port: normal | stall:N | error:N | silent | misplaced | midway; comma-separated, one per robot in roster order
    [switch]$Fork,        # (with -Conduit) the first robot is the fork model (deploy/robot-sim/dev-fork.toml)
    [string]$RobotModels = "", # (with -Conduit) a deploy/robot-sim model per robot in roster order, comma-separated
    [string]$RobotStarts = "", # (with -Conduit) where each robot starts in roster order, x:y in metres, comma-separated; an empty entry keeps the robot's own
    [switch]$FirstRobotOutside, # (with -Conduit) the fleet waits for the first robot but robot-sim does not run it: a drill runs it as a robot server of its own
    [string]$Roster = "",  # (with -Conduit) an outside roster ([[robots]] id, model, start, body) run instead of the two dev robots
    [string]$Signal = "",  # (with -Conduit) a wireless field (deploy/robot-sim/signal-*.toml) the robots read their link from; below its drop line a robot's link fades (ADR-110)
    [string]$SwInstanceId = "", # the fleet's install on Solution's ledger (PROBE_SW_INSTANCE_ID), for a host with more than one in use
    [int]$FleetGrpcPort = 21061, # the fleet's gRPC port (FLEET_GRPC_ADDR): another one is another fleet address, as a simulation needs, for Solution keeps a simulation off a live fleet's
    [string]$BootWorld = "", # a world IR file the fleet boots with instead of the demo site: a simulation runs on the world its fleet stands on
    [switch]$SolutionDriven, # ADR-070 shape: order-sim boots idle (no ORDER_SIM_SCHEDULE) and only a solution start makes it publish
    [int]$Rate = 10,      # ORDER_SIM_RATE (10 = 10x wall clock, a demo shows quickly)
    [string]$Seed = "42"  # ORDER_SIM_SEED (BR-004: same seed, same sequence)
)

$ErrorActionPreference = "Stop"

# -Conduit runs mTLS by default (ADR-053): the embedded broker requires a client
# cert, and keeps each robot to the topics of the robot its cert names. Each
# virtual robot presents its own cert; the fleet reaches its broker in-process and
# presents none. Pass -Conduit -Plaintext for the cert-free dev loop.
if (($NoPatrol -or $RobotEquipment) -and -not $Conduit) {
    Write-Host "-NoPatrol and -RobotEquipment have no effect without -Conduit" -ForegroundColor Yellow
}
if ($RestartFleet -and $RestartSolution) { Write-Host "-RestartFleet and -RestartSolution restart one server each: give one" -ForegroundColor Red; exit 1 }
if ($ResetLedger -and ($RestartFleet -or $RestartSolution -or $Stop)) { Write-Host "-ResetLedger applies to a full start only" -ForegroundColor Red; exit 1 }
if ($BootWorld -and -not (Test-Path $BootWorld)) { Write-Host "-BootWorld: no file $BootWorld" -ForegroundColor Red; exit 1 }
$bootWorldPath = if ($BootWorld) { (Resolve-Path $BootWorld).Path } else { Join-Path (Split-Path -Parent $PSScriptRoot) "deploy\examples\demo-world.ir.json" }
if ($Fork -and $RobotModels) { Write-Host "-Fork and -RobotModels both pick the first robot's model: give one" -ForegroundColor Red; exit 1 }
if ($Roster -and -not $Conduit) { Write-Host "-Roster runs the drive simulator's robots: add -Conduit" -ForegroundColor Red; exit 1 }
if ($Signal -and -not $Conduit) { Write-Host "-Signal is read by the drive simulator's robots: add -Conduit" -ForegroundColor Red; exit 1 }
if ($Signal -and -not (Test-Path $Signal)) { Write-Host "-Signal: no file $Signal" -ForegroundColor Red; exit 1 }
if ($FirstRobotOutside -and ($Roster -or -not $Conduit)) { Write-Host "-FirstRobotOutside takes one of the two dev robots out of robot-sim: -Conduit without -Roster" -ForegroundColor Red; exit 1 }
if ($Roster -and ($Fork -or $RobotModels)) { Write-Host "-Roster names each robot's model: drop -Fork and -RobotModels" -ForegroundColor Red; exit 1 }
# A comma list reaches -File as one string.
$robotModelFiles = @($RobotModels -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
foreach ($file in $robotModelFiles) {
    if (-not (Test-Path (Join-Path (Split-Path -Parent $PSScriptRoot) "deploy\robot-sim\$file"))) {
        Write-Host "-RobotModels: no deploy/robot-sim/$file" -ForegroundColor Red; exit 1
    }
}
if ($RobotStarts -and -not $Conduit) { Write-Host "-RobotStarts places the drive simulator's robots: add -Conduit" -ForegroundColor Red; exit 1 }
if ($RobotStarts -and $Roster) { Write-Host "-Roster names each robot's start: drop -RobotStarts" -ForegroundColor Red; exit 1 }
# Empty entries stay, so ",3:20" moves the second robot only. Each start as the
# roster writes it, a float on either axis.
$robotStartLines = @(($RobotStarts -split ',') | ForEach-Object {
    $entry = $_.Trim()
    if (-not $entry) { "" }
    elseif ($entry -match '^(-?\d+(?:\.\d+)?)\s*:\s*(-?\d+(?:\.\d+)?)$') {
        $x = if ($Matches[1].Contains('.')) { $Matches[1] } else { "$($Matches[1]).0" }
        $y = if ($Matches[2].Contains('.')) { $Matches[2] } else { "$($Matches[2]).0" }
        "start = { x = $x, y = $y }"
    } else {
        Write-Host "-RobotStarts: '$entry' is not x:y in metres" -ForegroundColor Red; exit 1
    }
})

# The two virtual robots. The fleet and Solution know a robot by its robot instance
# id alone, so a full start runs each under the id of its serial's instance (see
# "robot ids" below); the Id here is for a Solution that has no such instance yet.
# Each starts on a world node (see deploy/README.md) so its first route plans. A
# robot's own certificate is named as `probe-cert-issue --robot` names it: the id
# without hyphens.
$simRobots = @(
    @{ Id = "11111111-1111-1111-1111-111111111111"; Serial = "CONDUIT-01"; X = 14; Y = 30 },  # N-WH-N
    @{ Id = "22222222-2222-2222-2222-222222222222"; Serial = "CONDUIT-02"; X = 14; Y = 10 }   # N-WH-S
)
$repo = Split-Path -Parent $PSScriptRoot
foreach ($r in $simRobots) { $r.Model =Join-Path $repo "deploy\robot-sim\dev-amr.toml"; $r.Start = "start = { x = $($r.X).0, y = $($r.Y).0 }" }
if ($robotStartLines.Count -gt $simRobots.Count) { Write-Host "-RobotStarts: $($robotStartLines.Count) starts for $($simRobots.Count) robots" -ForegroundColor Red; exit 1 }
for ($i = 0; $i -lt $robotStartLines.Count; $i++) { if ($robotStartLines[$i]) { $simRobots[$i].Start = $robotStartLines[$i] } }
# An outside roster's robots, read line by line from the shape robot-sim takes: each
# [[robots]] table's id, model, start, body, side margin and start charge, the last
# four kept as written. The simulated world places only a robot with a body (ADR-101), so dropping
# it here would run every robot unseen by the others' scanners; a dropped side margin
# would draw its fields at robot-sim's default, not the margin the fleet was given.
if ($Roster) {
    if (-not (Test-Path $Roster)) { Write-Host "-Roster: no file $Roster" -ForegroundColor Red; exit 1 }
    $rosterPath = (Resolve-Path $Roster).Path
    $rosterDir = Split-Path -Parent $rosterPath
    $simRobots = @()
    $current = $null
    foreach ($line in [IO.File]::ReadAllLines($rosterPath)) {
        if ($line -match '^\s*\[\[robots\]\]') { $current = @{}; $simRobots += $current; continue }
        if ($line -match '^\s*\[') { $current = $null; continue }
        if ($null -eq $current) { continue }
        if ($line -match '^\s*id\s*=\s*[''"]([0-9a-fA-F-]{36})[''"]') { $current.Id = $Matches[1].ToLower() }
        elseif ($line -match '^\s*model\s*=\s*[''"](.+)[''"]\s*$') { $current.ModelName = $Matches[1] }
        elseif ($line -match '^\s*start\s*=') { $current.Start = $line.Trim() }
        elseif ($line -match '^\s*body\s*=') { $current.Body = $line.Trim() }
        elseif ($line -match '^\s*side_margin_m\s*=') { $current.SideMargin = $line.Trim() }
        elseif ($line -match '^\s*start_soc\s*=') { $current.StartSoc = $line.Trim() }
    }
    if ($simRobots.Count -eq 0) { Write-Host "-Roster: $Roster lists no [[robots]]" -ForegroundColor Red; exit 1 }
    foreach ($r in $simRobots) {
        if (-not $r.Id) { Write-Host "-Roster: a [[robots]] table without a UUID id" -ForegroundColor Red; exit 1 }
        $name = if ($r.ModelName) { $r.ModelName } else { "dev-amr.toml" }
        $candidates = if ([IO.Path]::IsPathRooted($name)) { @($name) } else { @((Join-Path $rosterDir $name), (Join-Path $repo "deploy\robot-sim\$name")) }
        $r.Model = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
        if (-not $r.Model) { Write-Host "-Roster: robot $($r.Id) names model $name, found in neither $rosterDir nor deploy/robot-sim" -ForegroundColor Red; exit 1 }
    }
}
# The Fleet's order ledger (ADR-077): the dev database on the compose
# probe-timescale service. -ResetLedger acts on this database and no other.
$ledgerContainer = "probe-timescale"
$ledgerDb        = "probe_fleet"
$ledgerUrl       = "postgresql://probe:probe@localhost:5433/$ledgerDb"
$runtime = Join-Path $repo "storages\local-stack"   # gitignored (storages/)
$pidFile = Join-Path $runtime "stack.pids"
# The ids the running stack's fleet connects the two dev robots by, one a line in
# roster order; empty with an outside roster. A fleet restart connects the same ones
# whatever the robots are called by then, and the seed and the drills read them here.
$robotsFile = Join-Path $runtime "stack.robots"

function Info($m) { Write-Host $m -ForegroundColor Cyan }
function Ok($m)   { Write-Host $m -ForegroundColor Green }
function Warn($m) { Write-Host $m -ForegroundColor Yellow }
function Die($m)  { Write-Host $m -ForegroundColor Red; exit 1 }

# --- -Stop: tear down a running stack ---------------------------------------
if ($Stop) {
    if (-not (Test-Path $pidFile)) { Warn "no $pidFile — nothing recorded to stop"; exit 0 }
    foreach ($line in Get-Content $pidFile) {
        $parts = $line -split "\s+", 2
        $procId = [int]$parts[0]; $label = $parts[1]
        $p = Get-Process -Id $procId -ErrorAction SilentlyContinue
        if ($p) { Stop-Process -Id $procId -Force; Ok ("stopped {0} (pid {1})" -f $label, $procId) }
        else    { Warn ("{0} (pid {1}) already gone" -f $label, $procId) }
    }
    Remove-Item $pidFile -Force
    exit 0
}

New-Item -ItemType Directory -Force -Path $runtime | Out-Null

# --- preflight: data tier ---------------------------------------------------
$pg = docker inspect -f "{{.State.Health.Status}}" probe-postgres 2>$null
$rd = docker inspect -f "{{.State.Health.Status}}" probe-redis 2>$null
if ($pg -ne "healthy") { Die "postgres not healthy (got '$pg') — run: docker compose -f deploy/docker-compose.yml up -d" }
if ($rd -ne "healthy") { Die "redis not healthy (got '$rd') — run: docker compose -f deploy/docker-compose.yml up -d" }
# The Fleet's order ledger (ADR-077). Started here when absent: a data tier
# brought up before the service existed has no container for it yet.
$ts = docker inspect -f "{{.State.Health.Status}}" probe-timescale 2>$null
if ($ts -ne "healthy") {
    Info "starting probe-timescale (got '$ts')..."
    docker compose -f (Join-Path $repo "deploy\docker-compose.yml") up -d timescale | Out-Null
    for ($i = 0; $i -lt 30 -and $ts -ne "healthy"; $i++) {
        Start-Sleep -Seconds 2
        $ts = docker inspect -f "{{.State.Health.Status}}" probe-timescale 2>$null
    }
    if ($ts -ne "healthy") { Die "timescale not healthy (got '$ts') — run: docker compose -f deploy/docker-compose.yml up -d timescale" }
}
Ok "data tier: postgres + redis + timescale healthy"

# --- robot ids --------------------------------------------------------------
if ($Conduit -and -not $Roster -and -not $RestartFleet -and -not $RestartSolution) {
    # Before Solution's first start there is no table to ask.
    $table = docker exec probe-postgres psql -U probe -d probe_solution -tAc "SELECT to_regclass('public.robot_instances') IS NOT NULL" 2>$null
    foreach ($r in $simRobots) {
        $id = ""
        if ("$table".Trim() -eq "t") {
            $id = docker exec probe-postgres psql -U probe -d probe_solution -tAc "SELECT id FROM robot_instances WHERE serial_number = '$($r.Serial)'" 2>$null
            if ($LASTEXITCODE -ne 0) { Die "could not read $($r.Serial)'s robot instance from probe_solution" }
            $id = "$id".Trim()
        }
        if ($id) { $r.Id = $id; Ok "robot $($r.Serial) = robot instance $id" }
        else { Warn "Solution has no robot instance $($r.Serial): it runs as $($r.Id), which no roster names. Once a seed has made the instance, start the stack again (-Stop, then this command)" }
    }
}
foreach ($r in $simRobots) { $r.Cert = "robot-" + $r.Id.Replace("-", "") }

# Redis must hold the event stream's whole retention: with noeviction a full
# Redis refuses new entries and the Fleet stands under fleet_rewind_tail_stalled
# for the rest of the run. About 0.55 MB a minute per robot (deploy/README.md:
# 27 MB a minute with fifty), floored for the frame's fixed part, plus 40 % slack.
$segmentSecs = if ($env:REWIND_SEGMENT_SECS) { [int64]$env:REWIND_SEGMENT_SECS } else { 300 }
$retentionSecs = 2 * $segmentSecs
if ($env:REWIND_STREAM_RETENTION_SECS) { $retentionSecs = [math]::Max($retentionSecs, [int64]$env:REWIND_STREAM_RETENTION_SECS) }
$streamRobots = if ($simRobots) { $simRobots.Count } else { 2 }
$needMb = [math]::Ceiling(($retentionSecs / 60) * [math]::Max(5, 0.55 * $streamRobots) * 1.4)
$maxMemory = [int64]((docker exec probe-redis redis-cli CONFIG GET maxmemory 2>$null) | Select-Object -Last 1)
if ($maxMemory -gt 0) {
    $maxMb = [math]::Floor($maxMemory / 1MB)
    if ($needMb -gt $maxMb) {
        Die ("redis maxmemory {0} MB cannot hold {1} s of the event stream for {2} robots (about {3} MB) — recreate it larger: `$env:REDIS_MAXMEMORY='{4}gb'; docker compose -f deploy/docker-compose.yml up -d redis" -f $maxMb, $retentionSecs, $streamRobots, $needMb, [math]::Ceiling($needMb / 1024))
    }
    $usedMemory = [int64](((docker exec probe-redis redis-cli INFO memory 2>$null) | Select-String '^used_memory:(\d+)').Matches[0].Groups[1].Value)
    if ($usedMemory -gt $maxMemory / 2) {
        Warn ("redis already holds {0} MB of {1} MB — entries an earlier run left within the retention count against this one" -f [math]::Floor($usedMemory / 1MB), $maxMb)
    }
    Ok ("redis: {0} MB holds {1} s of the event stream for {2} robots (about {3} MB)" -f $maxMb, $retentionSecs, $streamRobots, $needMb)
}

# One SQL statement against the dev ledger; the trimmed output, or "" when the
# schema is not there yet (the fleet migrates it on its first start).
function Ledger-Sql($sql) {
    $out = docker exec $ledgerContainer psql -U probe -d $ledgerDb -tAc $sql 2>$null
    if ($LASTEXITCODE -ne 0) { return "" }
    return ("$out").Trim()
}
function Unfinished-Orders {
    $n = Ledger-Sql "SELECT count(*) FROM ledger.orders WHERE finished_at IS NULL"
    if ($n -match '^\d+$') { return [int]$n } else { return 0 }
}

# --- shared secrets (persisted in the gitignored runtime dir) ---------------
$jwtFile = Join-Path $runtime "jwt.secret"
if (-not (Test-Path $jwtFile)) {
    # >= 32 bytes; the Fleet refuses a shorter one.
    $bytes = New-Object byte[] 32
    [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    ([System.BitConverter]::ToString($bytes) -replace "-", "").ToLower() | Set-Content -NoNewline $jwtFile
}
$jwt = (Get-Content -Raw $jwtFile).Trim()

$otaKey = Join-Path $runtime "ota-signing.key"
$signBin = Join-Path $repo "target\debug\solution-sign-package.exe"
$fleetBin = Join-Path $repo $(if ($ReleaseFleet) { "target\release\fleet-serve.exe" } else { "target\debug\fleet-serve.exe" })
$robotSimBin = Join-Path $repo $(if ($ReleaseRobotSim) { "target\release\robot-sim-serve.exe" } else { "target\debug\robot-sim-serve.exe" })

# --- build (mTLS variant unless -Plaintext) ---------------------------------
$feat = if ($Plaintext) { "insecure-plaintext" } else { "" }
if (-not $NoBuild -and -not $RestartFleet -and -not $RestartSolution) {
    Info "building server binaries$(if ($Plaintext){' (insecure-plaintext)'})$(if ($ReleaseFleet){' (fleet release)'})..."
    Push-Location $repo
    $fleetFeat = if ($Plaintext) { "serve,insecure-plaintext" } else { "serve" }
    $solFeat   = if ($Plaintext) { "insecure-plaintext" } else { "" }
    $fleetBuild = @("-p", "probe-fleet-server", "--features", $fleetFeat, "--bin", "fleet-serve")
    if ($ReleaseFleet) {
        & cargo build --release @fleetBuild
        if ($LASTEXITCODE -ne 0) { Pop-Location; Die "cargo build (fleet, release) failed" }
        $fleetBuild = @()
    }
    & cargo build @fleetBuild `
        -p probe-solution-server $(if($solFeat){"--features"}) $solFeat --bin solution-serve --bin solution-sign-package
    if ($LASTEXITCODE -ne 0) { Pop-Location; Die "cargo build failed" }
    # order-sim builds on its own because it needs one feature the others do not:
    # `dev-schedule` is what makes ORDER_SIM_SCHEDULE an entrance at all (ADR-070),
    # and a shipped binary refuses that variable. Keeping it in the
    # command above would either spread the feature to the other packages or
    # silently drop it — and a dropped feature here fails at *runtime*, when the
    # simulator refuses the schedule this script hands it.
    $simFeat = "$fleetFeat,dev-schedule"
    & cargo build -p probe-order-sim-server --features $simFeat --bin order-sim-serve
    if ($LASTEXITCODE -ne 0) { Pop-Location; Die "cargo build (order-sim) failed" }
    if ($Conduit) {
        & cargo build $(if($ReleaseRobotSim){"--release"}) -p probe-robot-sim-server $(if($feat){"--features"}) $feat --bin robot-sim-serve
        if ($LASTEXITCODE -ne 0) { Pop-Location; Die "cargo build (robot-sim-serve$(if($ReleaseRobotSim){', release'})) failed" }
    }
    Pop-Location
}

# --- OTA signing key (real Ed25519, generated once; public → OTA_PUBLIC_KEY) -
if (-not (Test-Path $otaKey)) {
    Info "generating OTA signing key..."
    & $signBin keygen --out $otaKey | Out-Null
}
$otaPub = (& $signBin public --key $otaKey).Trim()
Ok "OTA public key: $otaPub"

# --- TLS material -----------------------------------------------------------
$certs = Join-Path $repo "deploy\certs"
if (-not $Plaintext) {
    # One client pair per kind of caller: each surface takes only its own kind.
    $pairs = @("solution-client","fleet-client","order-client")
    foreach ($f in @("ca.crt","server.crt","server.key") + ($pairs | ForEach-Object { "$_.crt"; "$_.key" })) {
        if (-not (Test-Path (Join-Path $certs $f))) {
            Die "missing deploy/certs/$f — issue certs: cargo run -p probe-tls --bin probe-cert-issue -- --out deploy/certs --host localhost --host 127.0.0.1 (certs from before roles: add --reissue)"
        }
    }
    # The broker takes a robot only with its own certificate: one missing is issued
    # here under the existing CA, all of them in one run.
    if ($Conduit) {
        $missing = @($simRobots | Where-Object {
            -not ((Test-Path (Join-Path $certs "$($_.Cert).crt")) -and (Test-Path (Join-Path $certs "$($_.Cert).key")))
        })
        if ($missing.Count -gt 0) {
            if (-not (Test-Path (Join-Path $certs "ca.key"))) {
                Die "missing robot certificates and no deploy/certs/ca.key to issue them under: cargo run -p probe-tls --bin probe-cert-issue -- --out deploy/certs --robot <id>"
            }
            Info "issuing $($missing.Count) robot certificates under the existing CA..."
            $issue = @("run", "-q", "-p", "probe-tls", "--bin", "probe-cert-issue", "--", "--out", $certs)
            foreach ($r in $missing) { $issue += @("--robot", $r.Id) }
            Push-Location $repo
            & cargo @issue | Out-Null
            $issued = $LASTEXITCODE
            Pop-Location
            if ($issued -ne 0) { Die "probe-cert-issue failed issuing the robot certificates" }
        }
    }
}

# --- launch helper ----------------------------------------------------------
$launched = @()
function Launch($label, $exe, $envMap, $log, $argList = @()) {
    foreach ($k in $envMap.Keys) { Set-Item -Path ("Env:{0}" -f $k) -Value $envMap[$k] }
    $start = @{ FilePath = $exe; PassThru = $true; NoNewWindow = $true
        RedirectStandardOutput = $log; RedirectStandardError = ($log -replace "\.log$", ".err.log") }
    if ($argList.Count -gt 0) { $start.ArgumentList = $argList }
    $p = Start-Process @start
    foreach ($k in $envMap.Keys) { Remove-Item -Path ("Env:{0}" -f $k) -ErrorAction SilentlyContinue }
    $script:launched += ,("{0} {1}" -f $p.Id, $label)
    Ok ("started {0} (pid {1}) → {2}" -f $label, $p.Id, $log)
    return $p
}

# TLS env blocks (empty when -Plaintext; the insecure-plaintext build ignores them)
$tlsServer = @{}
$tlsFleet  = @{}
$tlsFleetClient = @{}
$tlsOrderClient = @{}
$tlsSolutionClient = @{}
if (-not $Plaintext) {
    $tlsServer = @{ PROBE_TLS_CERT = "$certs\server.crt"; PROBE_TLS_KEY = "$certs\server.key" }
    $tlsFleet  = @{ PROBE_TLS_CERT = "$certs\server.crt"; PROBE_TLS_KEY = "$certs\server.key"; PROBE_TLS_CLIENT_CA = "$certs\ca.crt" }
    # Each caller presents the certificate of its kind, and each surface takes only
    # its own kind (ADR-041 Am.2): the fleet's for its pair and Solution's signal
    # surface, order-sim's for the fleet's OrderService, Solution's for agents and
    # the fleet's FleetService.
    $tlsFleetClient = @{ PROBE_TLS_CA = "$certs\ca.crt"; PROBE_TLS_CLIENT_CERT = "$certs\fleet-client.crt"; PROBE_TLS_CLIENT_KEY = "$certs\fleet-client.key" }
    $tlsOrderClient = @{ PROBE_TLS_CA = "$certs\ca.crt"; PROBE_TLS_CLIENT_CERT = "$certs\order-client.crt"; PROBE_TLS_CLIENT_KEY = "$certs\order-client.key" }
    $tlsSolutionClient = @{ PROBE_TLS_CA = "$certs\ca.crt"; PROBE_TLS_CLIENT_CERT = "$certs\solution-client.crt"; PROBE_TLS_CLIENT_KEY = "$certs\solution-client.key" }
}
$scheme = if ($Plaintext) { "http" } else { "https" }

# --- Fleet env (single source) ----------------------------------------------
# The order ledger (FLEET_LEDGER_DATABASE_URL) is also the restart-recovery
# store: a Fleet restart restores its unfinished orders, missions and bindings
# from it (ADR-077 ⑧).
#
# Get-FleetEnv is the single source for the Fleet's env so the -RestartFleet
# recovery drill relaunches with the exact same environment — no drift.
function Get-FleetEnv {
    $e = @{
        JWT_SECRET        = $jwt
        WORLD_IR_PATH     = $bootWorldPath
        REDIS_URL         = "redis://localhost:6379"
        # Order ledger (ADR-077); the ops-history URL defaults to the same instance.
        FLEET_LEDGER_DATABASE_URL = $ledgerUrl
        REWIND_DIR        = (Join-Path $runtime "rewind")
        DEMO_PATROL       = "N-C3,N-WH-N,N-SHIP,N-WH-S"
        # Two in-process stub robots for the demo loop. Named explicitly because
        # the fleet's default is 0 (ADR-070) — a deployment that wants
        # simulated robots says so, instead of a live site having to
        # remember to say it does not. This script is a development harness,
        # which is exactly the caller this knob is left for.
        FLEET_STUB_ROBOTS = "2"
        # Fleet -> Solution update-ready signals (Solution's fleet-signal surface).
        FLEET_SOLUTION_SIGNAL_ADDR = "127.0.0.1:27421"
        # Simulated robots know where they are from their first word, and a fresh ledger
        # knows none of them: the default minute would hold up every start and drill.
        FLEET_NEW_PLACE_WAIT_S = "3"
    } + $tlsFleet
    # The signal surface requires a client cert (PROBE_TLS_AGENT_CLIENT_CA below).
    if (-not $Plaintext) { $e += $tlsFleetClient }
    if ($SwInstanceId) { $e["PROBE_SW_INSTANCE_ID"] = $SwInstanceId }
    if ($FleetGrpcPort -ne 21061) { $e["FLEET_GRPC_ADDR"] = "127.0.0.1:$FleetGrpcPort" }
    if ($Conduit) {
        # Embed the MQTT broker (ADR-053) and expect the out-of-process robot below;
        # 0 stub robots so the real conduit robot is the whole fleet rather than
        # competing with simulated ones for the DEMO_PATROL missions.
        $e["CONDUIT_MQTT_LISTEN"] = "127.0.0.1:1883"
        # An outside roster's robots are Solution's: the fleet connects each one
        # its handed roster declares conduit for, under the serial Solution gave
        # it, once the handed world is in. The two dev robots are connected from the
        # start, whether a roster names them or not.
        $connected = @(Get-Content $robotsFile | Where-Object { $_ })
        if ($connected.Count -gt 0) { $e["CONDUIT_MQTT_ROBOTS"] = $connected -join "," }
        # The listener robots fetch their layout bundle from (ADR-087); the
        # handover names https://127.0.0.1:8443/files/v1/layout/<hash>.
        $e["CONDUIT_FILES_LISTEN"] = "127.0.0.1:8443"
        $e["FLEET_STUB_ROBOTS"]   = "0"
        # The robots wait for orders instead of patrolling, so an order reaches them.
        if ($NoPatrol) { $e.Remove("DEMO_PATROL") }
    }
    return $e
}

# --- -RestartFleet: recovery drill -----------------------------------------
# Kill only the Fleet pid recorded in stack.pids (mid-flight, no clean
# shutdown) and relaunch it against the same order ledger under the same TLS
# posture. Solution + order-sim keep running, so this exercises the real "the
# Fleet process died and came back" path: the restart banner says what the
# ledger brought back, and order-sim re-dials and settles its open orders.
if ($RestartFleet) {
    if (-not (Test-Path $pidFile)) { Die "no $pidFile — start a stack first (run without -RestartFleet)" }
    $lines = Get-Content $pidFile
    # A conduit stack embeds the broker in the fleet (ADR-053), so a restart must
    # keep -Conduit on — otherwise Get-FleetEnv omits the broker env, the fleet
    # relaunches broker-less, and the still-running robots have nothing to
    # reconnect to. Detect the
    # conduit stack from stack.pids so `-RestartFleet` alone suffices.
    if (-not $Conduit -and ($lines | Where-Object { $_ -match "\brobot-sim$" })) {
        $Conduit = $true
        Info "detected conduit stack in $pidFile — relaunching the fleet with its embedded broker"
    }
    if ($Conduit -and -not (Test-Path $robotsFile)) { Die "no $robotsFile to say which robots the fleet connects: -Stop the stack and start it again" }
    $fleetLine = $lines | Where-Object { $_ -match "\bfleet$" } | Select-Object -First 1
    if (-not $fleetLine) { Die "no fleet pid in $pidFile" }
    $fleetPid = [int](($fleetLine -split "\s+", 2)[0])
    Info "recovery drill: killing fleet pid $fleetPid (mid-flight)..."
    $fp = Get-Process -Id $fleetPid -ErrorAction SilentlyContinue
    if ($fp) { Stop-Process -Id $fleetPid -Force; Start-Sleep -Seconds 2 }
    else { Warn "fleet pid $fleetPid already gone — relaunching anyway" }
    Ok ("ledger holds {0} unfinished orders at the kill" -f (Unfinished-Orders))
    $fleetLog = Join-Path $runtime "fleet.log"
    $p = Launch "fleet" $fleetBin (Get-FleetEnv) $fleetLog
    # rewrite stack.pids with the new fleet pid so -Stop still tears the stack down
    ($lines | ForEach-Object { if ($_ -match "\bfleet$") { "{0} fleet" -f $p.Id } else { $_ } }) | Set-Content $pidFile
    $banner = $null
    for ($i = 0; $i -lt 60 -and -not $banner; $i++) {
        Start-Sleep -Milliseconds 500
        $banner = Select-String -Path $fleetLog -Pattern "restart recovery" -ErrorAction SilentlyContinue
    }
    Write-Host ""
    if ($banner) { Ok "fleet restarted:"; $banner | ForEach-Object { Write-Host ("  " + $_.Line) } }
    else { Warn "fleet restarted, but no recovery banner yet; see $fleetLog and $($fleetLog -replace '\.log$', '.err.log')" }
    Write-Host "  unfinished orders now: docker exec $ledgerContainer psql -U probe -d $ledgerDb -c `"SELECT state, count(*) FROM ledger.orders WHERE finished_at IS NULL GROUP BY state`""
    exit 0
}

# --- 1) Solution ------------------------------------------------------------
if ($RestartSolution) {
    if (-not (Test-Path $pidFile)) { Die "no $pidFile - start a stack first" }
    $lines = Get-Content $pidFile
    # The Solution of a conduit stack is started without the order simulator's address.
    if ($lines | Where-Object { $_ -match "\brobot-sim$" }) { $Conduit = $true }
}
$solEnv = @{
    DATABASE_URL   = "postgresql://probe:probe@localhost:5432/probe_solution"
    OTA_PUBLIC_KEY = $otaPub
    OTA_STORAGE_ROOT = (Join-Path $runtime "ota-storage")
    JWT_SECRET     = $jwt
    # Solution -> Fleet: InitFleet on solution start, SyncFleet on master-data
    # edits, and the OTA update notice. Under mTLS the client cert below is the
    # service identity the fleet and the host agents check.
    FLEET_GRPC_URL = "$scheme`://127.0.0.1:$FleetGrpcPort"
} + $tlsServer + $tlsSolutionClient
if (-not $Conduit) {
    # Solution -> order-sim SyncSimulation push (ADR-043): the Solution pushes a
    # Running(Simulation) solution's active scenario to the simulator.
    # Off in conduit mode, where order-sim is not launched.
    $solEnv["ORDER_SIM_GRPC_URL"] = "$scheme`://127.0.0.1:21081"
}
if (-not $Plaintext) {
    # mTLS hardening: the agent-reporting (27420) and fleet-signal (27421)
    # service surfaces require client certs via their own CA, without pulling the
    # browser-facing HTTP API (8080, bearer auth) into mTLS. Peers on those
    # surfaces (host agents, the Fleet) must present a client cert signed by this CA.
    $solEnv["PROBE_TLS_AGENT_CLIENT_CA"] = "$certs\ca.crt"
}
$solutionBin = Join-Path $repo "target\debug\solution-serve.exe"
if ($RestartSolution) {
    $line = $lines | Where-Object { $_ -match "\bsolution$" } | Select-Object -First 1
    if (-not $line) { Die "no solution pid in $pidFile" }
    Stop-Process -Id ([int](($line -split "\s+", 2)[0])) -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
    # Its earlier run's log is kept beside the new one's.
    $solutionLog = Join-Path $runtime "solution.log"
    if (Test-Path $solutionLog) { Move-Item $solutionLog (Join-Path $runtime "solution-before-restart.log") -Force }
    $p = Launch "solution" $solutionBin $solEnv $solutionLog
    ($lines | ForEach-Object { if ($_ -match "\bsolution$") { "{0} solution" -f $p.Id } else { $_ } }) | Set-Content $pidFile
    exit 0
}
Launch "solution" $solutionBin $solEnv (Join-Path $runtime "solution.log") | Out-Null

# --- 2) Fleet ---------------------------------------------------------------
# A full start is a new run, but the order ledger is not cleared: never losing
# an order holds across runs too. The stub robots get new ids, so the previous
# run's work under way fails once the claim window closes and is reported.
# -ResetLedger empties the dev ledger instead. (order-sim stamps each run into
# its external ids, so those do not collide.)
if ($ResetLedger) {
    # Only the compose dev database: this empties every order it holds, and the
    # fleet's own state about the work under those orders (ledger.fleet_state:
    # its own moves, held work, cancels out, doors left open), which names their
    # tasks and would otherwise come back in the new run against no order.
    # Settings, run records, counters and people's statements stay.
    if ($ledgerDb -ne "probe_fleet" -or $ledgerUrl -notmatch '@localhost:5433/probe_fleet$') {
        Die "-ResetLedger refuses $ledgerUrl - it only empties the local dev ledger"
    }
    $gone = Ledger-Sql "SELECT count(*) FROM ledger.orders"
    if ($gone -notmatch '^\d+$') { $gone = 0 }
    $null = docker exec $ledgerContainer psql -U probe -d $ledgerDb -v ON_ERROR_STOP=1 -qc "DO `$`$ BEGIN IF to_regclass('ledger.orders') IS NOT NULL THEN TRUNCATE ledger.orders CASCADE; END IF; IF to_regclass('ledger.fleet_state') IS NOT NULL THEN TRUNCATE ledger.fleet_state; END IF; END `$`$"
    if ($LASTEXITCODE -ne 0) { Die "-ResetLedger: truncating ledger.orders and ledger.fleet_state on $ledgerDb failed" }
    Warn "order ledger RESET (-ResetLedger): the whole dev ledger $ledgerDb emptied - all $gone orders, finished ones included, with their events and the fleet's state about their work"
} else {
    $left = Unfinished-Orders
    if ($left -gt 0) {
        Warn "order ledger: $left unfinished orders from earlier runs will be restored; those on robots that do not return fail after the claim window (-ResetLedger empties the dev ledger)"
    }
}
Start-Sleep -Seconds 2
if ($Conduit) { [IO.File]::WriteAllLines($robotsFile, [string[]]@(if (-not $Roster) { $simRobots | ForEach-Object { $_.Id } })) }
elseif (Test-Path $robotsFile) { Remove-Item $robotsFile -Force }
Launch "fleet" $fleetBin (Get-FleetEnv) (Join-Path $runtime "fleet.log") | Out-Null

# --- 3) third process: conduit robot (conduit mode) or order-sim -------------
Start-Sleep -Seconds 3
if ($Conduit) {
    # The drive simulator runs both virtual robots in one process (ADR-070), each
    # the robot server's robot on virtual devices, reaching the fleet only through
    # the embedded broker (ADR-053). A robot re-dials the broker persistently, so a
    # `-Stop` + restart of the fleet alone lets it rejoin and be tasked again. The
    # roster says where each starts and, under mTLS, which certificate it presents:
    # a service certificate names no robot and is refused. Each robot keeps its
    # lifetime counters in its own folder under robot-sim-data.
    # Generated TOML is UTF-8 without a byte order mark, and every path a basic
    # string with its backslashes, quotes and control characters escaped: a
    # checkout under a non-ASCII folder, one with an apostrophe or one holding
    # DEL (a Windows folder name may, a TOML string may not) must name the same files.
    $utf8 = New-Object System.Text.UTF8Encoding $false
    function TomlString([string]$s) {
        $body = $s -replace '\\', '\\' -replace '"', '\"'
        $body = [regex]::Replace($body, '[\x00-\x1F\x7F]', { param($m) '\u{0:X4}' -f [int][char]$m.Value })
        '"' + $body + '"'
    }
    # The equipment's behaviour is the PIO module's `scenario` in each model: one
    # -RobotEquipment value for every robot, or one per robot in roster order.
    $scenarios = @($RobotEquipment -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    function SimModel([string]$model, [int]$robot) {
        $scenario = if ($scenarios.Count -eq 1) { $scenarios[0] } elseif ($robot -lt $scenarios.Count) { $scenarios[$robot] } else { "" }
        if (-not $scenario) { return $model }
        $text = [IO.File]::ReadAllText($model, $utf8) -replace 'scenario = "normal"', "scenario = `"$scenario`""
        $model = Join-Path $runtime "robot-sim-$($robot + 1)-$(Split-Path -Leaf $model)"
        [IO.File]::WriteAllText($model, $text, $utf8)
        return $model
    }
    # Not $fork: PowerShell names are case-blind, so that would assign a path to
    # the -Fork switch and stop the script.
    # @() round it: an `if` hands a one-file list on as the bare string, and
    # indexing that picks a character, not the file.
    $files = @(if ($Fork) { "dev-fork.toml" } else { $robotModelFiles })
    # Not $roster: names are case-blind, so that would assign to the string -Roster
    # parameter and join the lines into one.
    $rosterLines = @("data_dir = 'robot-sim-data'", "", "[fleet]", "brokers = ['127.0.0.1:1883']")
    if (-not $Plaintext) { $rosterLines += "ca = $(TomlString "$certs\ca.crt")" }
    # Whether a model names where it starts in its [simulation] table: the roster
    # then leaves the start to it, as a robot drilled where it stands needs.
    function ModelStarts([string]$path) {
        $section = ""
        foreach ($line in [IO.File]::ReadAllLines($path, $utf8)) {
            if ($line -match '^\s*\[([^\]]+)\]') { $section = $Matches[1].Trim() }
            elseif ($section -eq "simulation" -and $line -match '^\s*start\s*=') { return $true }
        }
        return $false
    }
    for ($i = 0; $i -lt $simRobots.Count; $i++) {
        $r = $simRobots[$i]
        # Still on the fleet's list of conduit robots: the drill that runs it
        # connects it under the same id.
        if ($FirstRobotOutside -and $i -eq 0) { $r.Outside = $true; continue }
        $chosen = if ($i -lt $files.Count) { Join-Path $repo "deploy\robot-sim\$($files[$i])" } else { $r.Model }
        $model = SimModel $chosen $i
        # The summary at the end names the model the robot runs.
        $r.Model = $chosen
        $rosterLines += @("", "[[robots]]", "id = '$($r.Id)'", "model = $(TomlString $model)")
        if ($r.Start -and -not (ModelStarts $model)) { $rosterLines += $r.Start }
        if ($r.Body) { $rosterLines += $r.Body }
        if ($r.SideMargin) { $rosterLines += $r.SideMargin }
        if ($r.StartSoc) { $rosterLines += $r.StartSoc }
        if (-not $Plaintext) {
            $rosterLines += @("cert = $(TomlString "$certs\$($r.Cert).crt")",
                "key = $(TomlString "$certs\$($r.Cert).key")")
        }
    }
    $rosterFile = Join-Path $runtime "robot-sim-roster.toml"
    [IO.File]::WriteAllLines($rosterFile, [string[]]$rosterLines, $utf8)
    # The robots' own lines (tasks taken, done and failed) are at info. The entrance for
    # causes inside the robots (ADR-101) listens on 21111 and takes the fleet's token.
    $simEnv = @{ RUST_LOG = $(if ($env:ROBOT_SIM_LOG) { $env:ROBOT_SIM_LOG } else { "info" }); JWT_SECRET = $jwt } + $tlsServer
    $simArgs = @("--roster", $rosterFile)
    if ($Signal) { $simArgs += @("--signal", (Resolve-Path $Signal).Path) }
    Launch "robot-sim" $robotSimBin $simEnv `
        (Join-Path $runtime "robot-sim.log") $simArgs | Out-Null
} else {
    # order-sim binds its own defaults (21071/21081/21091, all below the ephemeral
    # range — ADR-057), so no port overrides are needed here.
    $osimEnv = @{
        JWT_SECRET     = $jwt
        FLEET_GRPC_URL = "$scheme`://127.0.0.1:$FleetGrpcPort"
        ORDER_SIM_RATE = "$Rate"
        ORDER_SIM_SEED = $Seed
    } + $tlsServer + $tlsOrderClient
    # -SolutionDriven is the shipping shape (ADR-070): no schedule file, so order-sim
    # boots idle and the *only* way it publishes is a solution start pushing its
    # scenario over SyncSimulation. Without the switch we keep the demo loop, where
    # the file is an explicit "run it" from whoever placed it (the dev exception).
    if (-not $SolutionDriven) {
        $osimEnv["ORDER_SIM_SCHEDULE"] = (Join-Path $repo "deploy\examples\demo-order-schedule.json")
    }
    Launch "order-sim" (Join-Path $repo "target\debug\order-sim-serve.exe") $osimEnv (Join-Path $runtime "order-sim.log") | Out-Null
}

# --- record PIDs, print the operator crib -----------------------------------
$launched | Set-Content $pidFile

# A process that exits on start would otherwise pass for a stack that is up.
# The usual cause: -NoBuild runs the binaries as last built, and a plain cargo
# build or test leaves TLS-only ones that a -Plaintext run cannot start.
Start-Sleep -Seconds 3
$dead = @()
foreach ($entry in $launched) {
    $parts = $entry -split "\s+", 2
    if (-not (Get-Process -Id ([int]$parts[0]) -ErrorAction SilentlyContinue)) { $dead += $parts[1] }
}
if ($dead.Count -gt 0) {
    foreach ($label in $dead) {
        $errLog = Join-Path $runtime "$label.err.log"
        Warn "$label exited on start - last lines of ${errLog}:"
        if (Test-Path $errLog) { Get-Content $errLog -Tail 3 | ForEach-Object { Write-Host "  $_" } }
    }
    if ($NoBuild) { Warn "-NoBuild: rebuild with the matching features (drop -NoBuild) if the error is about TLS" }
    Die ("stack incomplete: {0} not running (the rest stays up; -Stop tears it down)" -f ($dead -join ", "))
}
$ws = if ($Plaintext) { "ws" } else { "wss" }
Write-Host ""
Ok "stack up — 3 processes, $(if($Plaintext){'plaintext'}else{'mTLS'}), real DB$(if($Conduit){" · drive simulator, $($simRobots.Count) robots over conduit MQTT"})"
Write-Host "  Solution  $scheme`://127.0.0.1:8080"
Write-Host "  Fleet     $scheme`://127.0.0.1:$FleetGrpcPort (gRPC) · $ws`://127.0.0.1:8081/ws"
if ($Conduit) {
    foreach ($r in $simRobots | Select-Object -First 10) {
        if ($r.Outside) { Write-Host "  robot $($r.Serial) $($r.Id) not in robot-sim: the fleet waits for it on broker 127.0.0.1:1883"; continue }
        Write-Host "  robot $("$($r.Serial) $($r.Id)".Trim()) $(Split-Path -Leaf $r.Model) $($r.Start) → broker 127.0.0.1:1883 (fleet-embedded)"
    }
    if ($simRobots.Count -gt 10) { Write-Host "  … and $($simRobots.Count - 10) more (roster: $runtime\robot-sim-roster.toml)" }
    Write-Host ""
    Write-Host "watch the robots take and finish their tasks over MQTT:"
    Write-Host "  Get-Content -Wait $runtime\robot-sim.log   # 'fleet link: task … done'"
} else {
    Write-Host "  order-sim $scheme`://127.0.0.1:21071/state"
    Write-Host ""
    Write-Host "watch the round-trip (order lifecycle events on the Fleet stream):"
    Write-Host "  docker exec probe-redis redis-cli --raw XREVRANGE probe:fleet:events + - COUNT 300 |" -NoNewline
    Write-Host " Select-String -Context 0,1 '^OrderStatus$'"
}
Write-Host "logs: $runtime"
Write-Host "stop: powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Stop"
