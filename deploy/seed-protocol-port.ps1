# deploy/seed-protocol-port.ps1 - a live solution whose world has an equipment
# port the robot runs a protocol at, served by the local fleet (ADR-085)
#
# Prepares, over the Solution REST API of a stack run-local-stack started, what an
# equipment port end to end needs, and promotes it:
#
#   - a fleet install on this host pointing at the local fleet (ADR-082 D10)
#   - a robot model with the PIO module the protocol's medium asks for, and the
#     conduit stand-in robot (serial CONDUIT-01) as its instance
#   - a conveyor with port A1 running the standard transfer protocol (the
#     equipment hands the payload over, the robot receives)
#   - a blank background, two nodes (N1 at the stand-in robot's start pose,
#     N2 at the port), a zone, and the conveyor placed with its port on N2
#   - a solution on that map with that install and robot, promoted to live
#
# Every step finds what an earlier run made before making it, so running again
# changes nothing. The demo solution is left alone.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol -RobotDriveMs 3000
#   powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext
#
# Starting the solution hands the fleet its world (the port and its protocol
# body) and its roster (the robot with its PIO module). The fleet swaps the world
# in once the work it restored from the order ledger has ended, about a minute.
# A fleet started later picks this solution at its handover: the install carries
# this host's name, which passes over the solutions that name no install. The
# script ends by printing the order to send.

param(
    [string]$Solution = "http://127.0.0.1:8080",
    # The developer seat the Solution bootstraps: registering the stand-in fleet
    # package needs the Developer role, the one rung an Administrator does not reach.
    [string]$User = "developer",
    [string]$Password = "developer",
    [switch]$Plaintext,                       # the stack runs with -Plaintext (fleet gRPC over http)
    [ValidateSet("RF", "IR")] [string]$Medium = "RF"
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$runtime = Join-Path $repo "storages\local-stack"
$otaKey = Join-Path $runtime "ota-signing.key"
$signBin = Join-Path $repo "target\debug\solution-sign-package.exe"
$scheme = if ($Plaintext) { "http" } else { "https" }

$name = "dev-protocol-port"
$robotSerial = "CONDUIT-01"     # the conduit stand-in's serial (fleet serve.rs)
$portNode = "N2"
$placement = "pl-1"
$portId = "$placement-A1"

function Info($m) { Write-Host "[seed] $m" -ForegroundColor Cyan }
function Ok($m)   { Write-Host "[seed] $m" -ForegroundColor Green }
function Die($m)  { Write-Host "[seed] $m" -ForegroundColor Red; exit 1 }

$headers = @{}

# One JSON call. The body goes out as UTF-8 bytes: Windows PowerShell would
# otherwise send a non-ASCII string in the console code page.
function Api([string]$Method, [string]$Path, $Body = $null) {
    $req = @{ Method = $Method; Uri = "$Solution/api/v1$Path"; Headers = $headers }
    if ($null -ne $Body) {
        $json = $Body | ConvertTo-Json -Depth 20 -Compress
        $req.Body = [Text.Encoding]::UTF8.GetBytes($json)
        $req.ContentType = "application/json; charset=utf-8"
    }
    try {
        return Invoke-RestMethod @req
    } catch {
        $detail = $_.ErrorDetails.Message
        Die "$Method $Path failed: $($_.Exception.Message) $detail"
    }
}

# The first item of `path` whose `field` is `value`, or $null.
function Find([string]$Path, [string]$Field, [string]$Value) {
    $q = "page=0&page_size=100&filter[$Field]=" + [Uri]::EscapeDataString($Value)
    $page = Api GET "$Path`?$q"
    return @($page.items) | Where-Object { $_.$Field -eq $Value } | Select-Object -First 1
}

function Ensure([string]$Path, [string]$Field, [string]$Value, $Body) {
    $found = Find $Path $Field $Value
    if ($found) { return $found }
    Info "creating $Path $Value"
    return Api POST $Path $Body
}

# --- sign in ------------------------------------------------------------------
try {
    $login = Invoke-RestMethod -Method POST -Uri "$Solution/api/v1/auth/login" `
        -ContentType "application/json" -Body (@{ username = $User; password = $Password } | ConvertTo-Json)
} catch {
    Die "cannot sign in at $Solution - is the stack up (deploy/run-local-stack.ps1)? $($_.Exception.Message)"
}
$headers.Authorization = "Bearer $($login.access_token)"

# --- 1) the fleet install on this host ------------------------------------------
# A live solution needs one (ADR-082 D10). It is recorded under a package of its
# own, uploaded once and signed with the stack's OTA key, so nothing here leans
# on rows another seed left.
$hostName = $env:COMPUTERNAME
$serviceUrl = "$scheme`://127.0.0.1:21061"
$package = Ensure "/sw-packages" "name" "$name-fleet" @{ name = "$name-fleet"; target_device_type = "server" }
$instance = @(Api GET "/sw-instances?page=0&page_size=500").items |
    Where-Object { $_.host_name -eq $hostName -and $_.package_name -eq "$name-fleet" } |
    Select-Object -First 1
if (-not $instance) {
    $release = (Api GET "/sw-releases?page=0&page_size=100&filter[package_id]=$($package.id)").items |
        Select-Object -First 1
    if (-not $release) {
        if (-not (Test-Path $signBin)) { Die "missing $signBin - build the stack first" }
        if (-not (Test-Path $otaKey)) { Die "missing $otaKey - run deploy/run-local-stack.ps1 once" }
        $placeholder = Join-Path $runtime "$name-fleet.bin"
        [IO.File]::WriteAllText($placeholder, "a stand-in for the fleet build, so a live solution can name an install`n")
        $signature = ((& $signBin sign --key $otaKey $placeholder) | Select-String "^signature:").ToString().Split(":")[1].Trim()
        Info "uploading release 0.0.0-dev of $name-fleet"
        $up = & curl.exe -s -f -X POST "$Solution/api/v1/sw-releases" -H "Authorization: Bearer $($login.access_token)" `
            -F "package_id=$($package.id)" -F "version=0.0.0-dev" -F "os=windows" -F "signature=$signature" `
            -F "file=@$placeholder"
        if ($LASTEXITCODE -ne 0) { Die "release upload failed" }
        $release = (Api GET "/sw-releases?page=0&page_size=100&filter[package_id]=$($package.id)").items |
            Select-Object -First 1
    }
    $artifact = @((Api GET "/sw-releases/$($release.id)").artifacts) | Select-Object -First 1
    if (-not $artifact) { Die "release $($release.id) has no artifact" }
    Info "creating the fleet install on $hostName -> $serviceUrl"
    $instance = Api POST "/sw-instances" @{
        artifact_id  = $artifact.id
        host_name    = $hostName
        host_address = "127.0.0.1"
        state        = "Running"
        service_url  = $serviceUrl
    }
} elseif ($instance.service_url -ne $serviceUrl) {
    # A stack started again under the other TLS posture: an install left on the old
    # scheme keeps the solution from reaching the fleet, which then never takes the
    # world. The update replaces the whole row, so the rest is sent back as it was.
    Info "pointing the fleet install on $hostName at $serviceUrl (was $($instance.service_url))"
    $instance = Api PUT "/sw-instances/$($instance.id)" @{
        artifact_id       = $instance.artifact_id
        host_name         = $instance.host_name
        host_address      = $instance.host_address
        host_kind         = $instance.host_kind
        organization_id   = $instance.organization_id
        agent_instance_id = $instance.agent_instance_id
        source            = $instance.source
        state             = $instance.state
        installed_at      = $instance.installed_at
        last_seen_at      = $instance.last_seen_at
        robot_instance_id = $instance.robot_instance_id
        equipment_id      = $instance.equipment_id
        service_url       = $serviceUrl
    }
}
Ok "fleet install $($instance.id) on $hostName"

# --- 2) the robot: the stand-in, with the PIO module ------------------------------
$pio = if ($Medium -eq "RF") { "pio_rf" } else { "pio_ir" }
$model = Ensure "/robot-models" "name" "$name-amr" @{
    name         = "$name-amr"
    robot_type   = "AMR"
    robot_kind   = "amr"
    capabilities = @("navigation", "load_handling", $pio)
    width_mm     = 600
    depth_mm     = 900
    drive        = "differential"
    payload_slots = @{ rows = 1; cols = 1; levels = 1; cells = @(@{ id = "A1"; row = 0; col = 0; level = 0 }) }
}
$robot = Ensure "/robot-instances" "serial_number" $robotSerial @{ model_id = $model.id; serial_number = $robotSerial }
if ($robot.model_id -ne $model.id) {
    Die "robot $robotSerial already exists under another model ($($robot.model_id)); give that model $pio or remove the robot"
}
Ok "robot $robotSerial ($pio)"

# --- 3) the conveyor with a protocol port -------------------------------------------
$protocol = (Api GET "/protocols?page=0&page_size=100&filter[is_system]=true&filter[template]=transfer&filter[medium]=$Medium").items |
    Select-Object -First 1
if (-not $protocol) { Die "no standard transfer protocol for $Medium - the seed migrations did not run" }
$conveyorType = (Api GET "/equipment-types?page=0&page_size=10&filter[kind]=Conveyor&filter[is_system]=true").items |
    Select-Object -First 1
if (-not $conveyorType) { Die "no standard conveyor type" }
$port = @{ id = "A1"; direct_comm = @{ protocol_id = $protocol.id } }
if ($Medium -eq "RF") { $port.comm_id = "DEV-A1" }
$unit = Ensure "/equipments" "name" "$name-conveyor" @{ name = "$name-conveyor"; type_id = $conveyorType.id; ports = @($port) }
Ok "conveyor $($unit.id), port A1 runs $($protocol.name)"

# --- 4) the background ------------------------------------------------------------------
$map = Ensure "/maps" "name" "$name-map" @{ name = "$name-map" }
$versions = Api GET "/maps/$($map.id)/versions?page=0&page_size=1"
if (-not @($versions.items).Count) {
    Info "publishing a blank background"
    $job = Api POST "/maps/$($map.id)/versions/blank" @{ width_m = 40; height_m = 40 }
    for ($i = 0; $i -lt 60; $i++) {
        $state = Api GET "/maps/$($map.id)/version-jobs/$($job.id)"
        if ($state.status -eq "completed") { break }
        if ($state.status -eq "failed") { Die "background publish failed: $($state.error)" }
        Start-Sleep -Milliseconds 500
    }
    if ($state.status -ne "completed") { Die "background publish did not finish within 30 s" }
}

# --- 5) the solution, its layout, robot, promotion ------------------------------------------
$sol = Find "/solutions" "name" $name
if (-not $sol) {
    Info "creating solution $name"
    $sol = Api POST "/solutions" @{ name = $name; map_id = $map.id; fleet_sw_instance_id = $instance.id }
}
if ($sol.lifecycle -ne "live") {
    # N1 is where the stand-in robot reports itself (run-local-stack: 14, 30), so it
    # starts on the graph; N2 is the port's contact node.
    Api PUT "/solutions/$($sol.id)/overlay" @{ data = @{
        zones = @(@{ id = "z1"; name = "work-area"; taxonomy = "work"; polygon = @(@(10, 26), @(22, 26), @(22, 34), @(10, 34)) })
        nodes = @(
            @{ id = "N1"; position = @{ x = 14; y = 30; theta = 0 } },
            @{ id = $portNode; position = @{ x = 18; y = 30; theta = 0 } }
        )
        links = @(
            @{ id = "L1"; from = "N1"; to = $portNode },
            @{ id = "L2"; from = $portNode; to = "N1" }
        )
        # The port sits on the conveyor's face toward N2 and faces back along the
        # link (theta = pi): a robot docks from the way it faces, and work at a port
        # with no pose waits (ADR-089).
        ports = @(@{
            id = $portId; equip_id = $placement; equipment_port_id = "A1"; node_id = $portNode
            pose = @{ x = 18.4; y = 30; theta = [Math]::PI }
        })
        equipments = @(@{ id = $placement; equipment_id = $unit.id; pose = @{ x = 19; y = 30; theta = 0 } })
    } } | Out-Null
    Api PUT "/solutions/$($sol.id)/robot-assignments" @{
        robot_assignments = @(@{ model_id = $model.id; instances = @($robot.id) })
    } | Out-Null
    Info "promoting $name"
    $promoted = Api POST "/solutions/$($sol.id)/promote" @{}
    if (-not $promoted.promoted) {
        $failed = @($promoted.gate.checks) | Where-Object { $_.status -eq "failed" } |
            ForEach-Object { "$($_.key): $($_.detail)" }
        Die "promotion gate failed: $($failed -join '; ')"
    }
    $sol = Api GET "/solutions/$($sol.id)"
} else {
    # A live definition cannot be written again, and one an earlier version of this
    # script made has a port with no pose, at which every pick waits for good.
    $live = Api GET "/solutions/$($sol.id)/overlay"
    if (@($live.data.ports) | Where-Object { -not $_.pose }) {
        Die "live solution $name has a port with no pose, so no robot can dock there - stop it, clone it, give the port a pose in the editor and promote the clone, or start from an empty dev database"
    }
}
if ($sol.state -notlike "Running*") {
    Info "starting $name"
    Api POST "/solutions/$($sol.id)/start" | Out-Null
}
Ok "solution $name ($($sol.id)) is live and started"

# --- what to run next -------------------------------------------------------------------------
$tls = if ($Plaintext) { "-plaintext" } else {
    "-cacert deploy/certs/ca.crt -cert deploy/certs/client.crt -key deploy/certs/client.key"
}
$order = '{"order_source":"MES","envelope":{"message_id":"' + [guid]::NewGuid() + '"},' +
    '"source_zone_id":"' + $portId + '","dest_zone_id":"N1","payload_type":"pallet",' +
    '"steps":[{"kind":"STEP_PICK","target":"' + $portId + '"},{"kind":"STEP_DROP","target":"N1"}]}'
Write-Host ""
Write-Host "The fleet swaps the world in once its restored work has ended (about a minute;"
Write-Host "fleet.log says 'reserved world swapped in'). Then order a pick at the port and"
Write-Host "a drop back at N1:"
Write-Host "  grpcurl $tls -import-path proto -proto order.proto -d '$order' 127.0.0.1:21061 probe.order.OrderService/SubmitOrder"
Write-Host "Watch storages/local-stack/fleet.log and conduit-robot.log."
