# deploy/doctor.ps1 — dev environment health check
#
# Verifies that a machine matches the environment described in
# .cowork/04_implementation/dev_environment_guide.md: required tools present,
# pinned versions honored, Docker daemon up, compose data tier healthy, and
# the protoc trap (PATH resolution blocked by application-control policy)
# not in effect. Windows PowerShell 5.1 compatible on purpose — it must run
# on a machine where nothing else is installed yet.
#
#   powershell -ExecutionPolicy Bypass -File deploy/doctor.ps1

$script:fail = 0
$script:warn = 0

function Check($name, $ok, $detail) {
    if ($ok) { Write-Host ("  PASS  {0}  {1}" -f $name, $detail) }
    else { Write-Host ("  FAIL  {0}  {1}" -f $name, $detail) -ForegroundColor Red; $script:fail++ }
}
function Warn($name, $detail) {
    Write-Host ("  WARN  {0}  {1}" -f $name, $detail) -ForegroundColor Yellow; $script:warn++
}
function Have($cmd) { return [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }

$repo = Split-Path -Parent $PSScriptRoot
Write-Host "Probe dev environment doctor ($repo)"

# --- core tools ------------------------------------------------------------
Check "git" (Have "git") $(if (Have "git") { (git --version) } else { "not found - winget install Git.Git" })

$rustOk = Have "rustc"
$rustDetail = "not found - winget install Rustlang.Rustup"
if ($rustOk) {
    $rustcV = (rustc --version)
    $rustDetail = $rustcV
    $pin = Select-String -Path (Join-Path $repo "rust-toolchain.toml") -Pattern 'channel\s*=\s*"([^"]+)"'
    if ($pin) {
        $want = $pin.Matches[0].Groups[1].Value
        if ($rustcV -notmatch [regex]::Escape($want)) {
            # rustup honors the toolchain file per-invocation; a mismatch here
            # usually just means the pinned toolchain isn't downloaded yet.
            Warn "rust-pin" "rustc reports '$rustcV' but rust-toolchain.toml pins $want (run 'cargo -V' in the repo to auto-install)"
        } else { $rustDetail = "$rustcV (pinned $want)" }
    }
}
Check "rustc" $rustOk $rustDetail

$nodeOk = Have "node"
$nodeDetail = "not found - winget install OpenJS.NodeJS"
if ($nodeOk) {
    $nodeV = (node --version)          # e.g. v24.18.0
    $major = [int]($nodeV.TrimStart("v").Split(".")[0])
    $nodeOk = ($major -ge 24)
    $nodeDetail = "$nodeV" + $(if (-not $nodeOk) { " (need >= 24)" } else { "" })
}
Check "node>=24" $nodeOk $nodeDetail
Check "npm" (Have "npm") $(if (Have "npm") { "v" + (npm --version) } else { "not found (ships with node)" })

# --- protoc (the 4551 trap) ------------------------------------------------
$protocCmd = Get-Command protoc -ErrorAction SilentlyContinue
if (-not $protocCmd) {
    Check "protoc" $false "not found - winget install Google.Protobuf"
} else {
    # Run via explicit path — that is what the PROTOC env var / rust-analyzer
    # setting must point at. PATH resolution may be policy-blocked (os error
    # 4551) even when this succeeds.
    $direct = $null
    try { $direct = & $protocCmd.Source --version 2>&1 } catch { }
    Check "protoc" ([bool]$direct) "$($protocCmd.Source) ($direct)"
    $viaPath = $null
    try { $viaPath = protoc --version 2>&1 } catch { }
    if (-not $viaPath) {
        Warn "protoc-path" "PATH-resolved execution blocked (os error 4551 class) - set PROTOC to the explicit path (guide 1-4)"
    }
    if (-not (Test-Path (Join-Path $repo ".vscode\settings.json"))) {
        Warn "protoc-ra" ".vscode/settings.json missing - rust-analyzer has no PROTOC (guide 1-4 snippet)"
    }
}

# --- docker + compose data tier -------------------------------------------
$dockerOk = Have "docker"
Check "docker-cli" $dockerOk $(if ($dockerOk) { (docker --version) } else { "not found - winget install Docker.DockerDesktop" })
if ($dockerOk) {
    $daemon = $null
    try { $daemon = docker info --format "ok" 2>$null } catch { }
    Check "docker-daemon" ($daemon -eq "ok") $(if ($daemon -eq "ok") { "running" } else { "not running - start Docker Desktop" })
    if ($daemon -eq "ok") {
        $services = @("probe-postgres", "probe-influxdb", "probe-grafana", "probe-redis", "probe-timescale")
        $ps = docker ps --format "{{.Names}}`t{{.Status}}"
        foreach ($svc in $services) {
            $line = $ps | Where-Object { $_ -match "^$svc\t" }
            if (-not $line) { Warn $svc "not running - cd deploy; docker compose up -d" }
            elseif ($line -notmatch "healthy" -and $svc -ne "probe-grafana") { Warn $svc ($line -replace "`t", " ") }
            else { Check $svc $true (($line -split "`t")[1]) }
        }
        # Solution's natural sort collation (migration 0007) needs a PostgreSQL built with
        # ICU: without it the migration fails and Solution does not start. Caught here,
        # before an upgrade, rather than by a Solution that will not come up.
        if ($ps | Where-Object { $_ -match "^probe-postgres\t" }) {
            # No quotes inside the arguments: Windows PowerShell drops them on the way
            # to a native command. chr(105) is 'i', the ICU provider.
            $icuSql = "select count(*) from pg_collation where collprovider::text = chr(105)"
            $icu = $null
            try {
                $pgUser = (docker exec probe-postgres printenv POSTGRES_USER 2>$null)
                if ($pgUser) { $icu = docker exec probe-postgres psql -U "$pgUser".Trim() -d postgres -tAc $icuSql 2>$null }
            } catch { }
            $icuCount = 0
            [void][int]::TryParse("$icu".Trim(), [ref]$icuCount)
            Check "postgres-icu" ($icuCount -gt 0) $(if ($icuCount -gt 0) { "$icuCount ICU collations" } else { "no ICU collation - Solution migration 0007 needs a PostgreSQL built with ICU" })
        }
    }
}

# --- client deps + playwright ---------------------------------------------
Check "client-deps" (Test-Path (Join-Path $repo "client\node_modules")) $(if (Test-Path (Join-Path $repo "client\node_modules")) { "client/node_modules present" } else { "missing - cd client; npm ci" })
$pwBrowsers = Join-Path $env:LOCALAPPDATA "ms-playwright"
$chromium = @(Get-ChildItem $pwBrowsers -Directory -Filter "chromium-*" -ErrorAction SilentlyContinue)
Check "playwright-chromium" ($chromium.Count -gt 0) $(if ($chromium.Count -gt 0) { $chromium[0].Name } else { "missing - cd client; npx playwright install chromium" })

# --- build cache size ------------------------------------------------------
# target/debug can grow to hundreds of GB (deps + incremental) and fill the drive.
# Nothing prunes it by age: rust-analyzer refreshes every fingerprint, so nothing
# ever looks old, and a size-capped sweep ends up removing almost everything. Size is
# the only honest signal and `cargo clean` the only honest remedy. One round of the
# local gates leaves about 20 GB; the line sits at three times that.
$targetDir = Join-Path $repo "target"
if (Test-Path $targetDir) {
    $targetGb = [math]::Round(((Get-ChildItem -LiteralPath $targetDir -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum / 1GB), 1)
    if ($targetGb -gt 60) { Warn "target-size" "$targetGb GB - cargo clean (then a full rebuild)" }
    else { Check "target-size" $true "$targetGb GB" }
}

# --- summary ---------------------------------------------------------------
Write-Host ""
if ($script:fail -gt 0) {
    Write-Host "doctor: $($script:fail) FAIL, $($script:warn) WARN" -ForegroundColor Red
    exit 1
} else {
    Write-Host "doctor: all checks passed ($($script:warn) WARN)" -ForegroundColor Green
    exit 0
}
