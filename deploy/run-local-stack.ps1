# deploy/run-local-stack.ps1 — bring up the 3-process control stack locally (TASK-067)
#
# Launches the three shipping server processes against the compose data tier so
# an order goes out and comes back in one real system:
#
#   Solution  (solution-serve)   HTTP 8080  · agent 47420 · fleet-signal 47421
#   Fleet     (fleet-serve)      gRPC 51061 · WebSocket 8081
#   order-sim (order-sim-serve)  HTTP 41071 · gRPC 41081  · peer 41091
#
# The round-trip proven here: order-sim publishes over **mTLS** to the Fleet's
# OrderService (client certificate required), the Fleet admits, mints missions,
# dispatches to its in-process stub robots, and the order reaches Completed. The
# Fleet's Redis event stream (`probe:fleet:events`) carries OrderReceived →
# MissionStarted → TaskCompleted → OrderCompleted, which is how you watch it.
#
# TLS is the default (this is the "실 mTLS + 다중프로세스 실기동" the ticket asks
# for). It builds without the `insecure-plaintext` feature and hands each process
# the certs under deploy/certs. Pass -Plaintext for a cert-free dev loop.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Plaintext
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Stop
#
# NOTE on ports (#164, TASK-067): order-sim's documented defaults (51071/51081/
# 51091) and the Fleet's 51061 sit inside the Windows dynamic/ephemeral range
# (49152-65535), so any outbound connection on the machine can be handed one of
# them as its source port and a later bind fails with WSAEADDRINUSE (10048) —
# observed for 51071 during bring-up. This script moves order-sim below the range
# (41071/41081/41091) to dodge it. The Fleet keeps 51061 (its default is wired
# into the console and the docs); relocating the whole service range below 49152
# is a repo-wide default change left as a follow-up decision.

[CmdletBinding()]
param(
    [switch]$Plaintext,   # cert-free dev loop (insecure-plaintext feature)
    [switch]$NoBuild,     # skip cargo build (use existing target/debug binaries)
    [switch]$Stop,        # kill a stack started by a previous run and exit
    [int]$Rate = 10,      # ORDER_SIM_RATE (10 = 10x wall clock, a demo shows quickly)
    [string]$Seed = "42"  # ORDER_SIM_SEED (BR-004: same seed, same sequence)
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$runtime = Join-Path $repo "storages\local-stack"   # gitignored (storages/)
$pidFile = Join-Path $runtime "stack.pids"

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
Ok "data tier: postgres + redis healthy"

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

# --- build (mTLS variant unless -Plaintext) ---------------------------------
$feat = if ($Plaintext) { "insecure-plaintext" } else { "" }
if (-not $NoBuild) {
    Info "building server binaries$(if ($Plaintext){' (insecure-plaintext)'})..."
    Push-Location $repo
    $fleetFeat = if ($Plaintext) { "serve,insecure-plaintext" } else { "serve" }
    $solFeat   = if ($Plaintext) { "insecure-plaintext" } else { "" }
    & cargo build -p probe-fleet-server --features $fleetFeat --bin fleet-serve `
        -p probe-order-sim-server --features $fleetFeat --bin order-sim-serve `
        -p probe-solution-server $(if($solFeat){"--features"}) $solFeat --bin solution-serve --bin solution-sign-package
    if ($LASTEXITCODE -ne 0) { Pop-Location; Die "cargo build failed" }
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
    foreach ($f in @("ca.crt","server.crt","server.key","client.crt","client.key")) {
        if (-not (Test-Path (Join-Path $certs $f))) {
            Die "missing deploy/certs/$f — issue certs: cargo run -p probe-tls --bin probe-cert-issue -- --out deploy/certs --host localhost --host 127.0.0.1"
        }
    }
}

# --- launch helper ----------------------------------------------------------
$launched = @()
function Launch($label, $exe, $envMap, $log) {
    foreach ($k in $envMap.Keys) { Set-Item -Path ("Env:{0}" -f $k) -Value $envMap[$k] }
    $p = Start-Process -FilePath $exe -PassThru -NoNewWindow `
        -RedirectStandardOutput $log -RedirectStandardError ($log -replace "\.log$", ".err.log")
    foreach ($k in $envMap.Keys) { Remove-Item -Path ("Env:{0}" -f $k) -ErrorAction SilentlyContinue }
    $script:launched += ,("{0} {1}" -f $p.Id, $label)
    Ok ("started {0} (pid {1}) → {2}" -f $label, $p.Id, $log)
    return $p
}

# TLS env blocks (empty when -Plaintext; the insecure-plaintext build ignores them)
$tlsServer = @{}
$tlsFleet  = @{}
$tlsClient = @{}
if (-not $Plaintext) {
    $tlsServer = @{ PROBE_TLS_CERT = "$certs\server.crt"; PROBE_TLS_KEY = "$certs\server.key" }
    $tlsFleet  = @{ PROBE_TLS_CERT = "$certs\server.crt"; PROBE_TLS_KEY = "$certs\server.key"; PROBE_TLS_CLIENT_CA = "$certs\ca.crt" }
    $tlsClient = @{ PROBE_TLS_CA = "$certs\ca.crt"; PROBE_TLS_CLIENT_CERT = "$certs\client.crt"; PROBE_TLS_CLIENT_KEY = "$certs\client.key" }
}
$scheme = if ($Plaintext) { "http" } else { "https" }

# --- 1) Solution ------------------------------------------------------------
$solEnv = @{
    DATABASE_URL   = "postgresql://probe:probe@localhost:5432/probe_solution"
    OTA_PUBLIC_KEY = $otaPub
    OTA_STORAGE_ROOT = (Join-Path $runtime "ota-storage")
    JWT_SECRET     = $jwt
} + $tlsServer
Launch "solution" (Join-Path $repo "target\debug\solution-serve.exe") $solEnv (Join-Path $runtime "solution.log") | Out-Null

# --- 2) Fleet ---------------------------------------------------------------
# FLEET_PERSIST_PATH turns on the durable restart-recovery store (ADR-051 D1
# FleetPersist, TASK-170 S3b): the Fleet writes its order ledger, missions, and
# bindings to this SQLite file every tick and reloads them on startup, so a Fleet
# restart mid-order does not orphan in-flight work. The file lives in the
# gitignored runtime dir; delete it (or -Stop then remove) for a clean slate.
$fleetEnv = @{
    JWT_SECRET        = $jwt
    WORLD_IR_PATH     = (Join-Path $repo "deploy\examples\demo-world.ir.json")
    REDIS_URL         = "redis://localhost:6379"
    REWIND_DIR        = (Join-Path $runtime "rewind")
    DEMO_PATROL       = "N-C3,N-WH-N,N-SHIP,N-WH-S"
    FLEET_PERSIST_PATH = (Join-Path $runtime "fleet-recovery.sqlite")
} + $tlsFleet
Start-Sleep -Seconds 2
Launch "fleet" (Join-Path $repo "target\debug\fleet-serve.exe") $fleetEnv (Join-Path $runtime "fleet.log") | Out-Null

# --- 3) order-sim (sub-ephemeral ports — see NOTE at top) -------------------
$osimEnv = @{
    JWT_SECRET         = $jwt
    FLEET_GRPC_URL     = "$scheme`://127.0.0.1:51061"
    ORDER_SIM_SCHEDULE = (Join-Path $repo "deploy\examples\demo-order-schedule.json")
    ORDER_SIM_RATE     = "$Rate"
    ORDER_SIM_SEED     = $Seed
    ORDER_SIM_HTTP_ADDR = "0.0.0.0:41071"
    ORDER_SIM_GRPC_ADDR = "0.0.0.0:41081"
    ORDER_SIM_PEER_ADDR = "127.0.0.1:41091"
} + $tlsServer + $tlsClient
Start-Sleep -Seconds 3
Launch "order-sim" (Join-Path $repo "target\debug\order-sim-serve.exe") $osimEnv (Join-Path $runtime "order-sim.log") | Out-Null

# --- record PIDs, print the operator crib -----------------------------------
$launched | Set-Content $pidFile
Write-Host ""
Ok "stack up — 3 processes, $(if($Plaintext){'plaintext'}else{'mTLS'}), real DB"
Write-Host "  Solution  $scheme`://127.0.0.1:8080"
Write-Host "  Fleet     $scheme`://127.0.0.1:51061 (gRPC) · $(if($Plaintext){'ws'}else{'wss'})://127.0.0.1:8081/ws"
Write-Host "  order-sim $scheme`://127.0.0.1:41071/state"
Write-Host ""
Write-Host "watch the round-trip (order lifecycle events on the Fleet stream):"
Write-Host "  docker exec probe-redis redis-cli XREVRANGE probe:fleet:events + - COUNT 300 |" -NoNewline
Write-Host " Select-String OrderCompleted"
Write-Host "logs: $runtime"
Write-Host "stop: powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Stop"
