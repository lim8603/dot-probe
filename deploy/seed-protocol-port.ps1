# deploy/seed-protocol-port.ps1 - a live solution whose world has equipment ports
# the robots run a protocol at, served by the local fleet (ADR-085)
#
# Prepares, over the Solution REST API of a stack run-local-stack started, what
# equipment work end to end needs for the stack's two simulated robots, and
# promotes it:
#
#   - a fleet install on this host pointing at the local fleet (ADR-082 D10)
#   - a robot model with the PIO module the protocols' medium asks for, and the
#     stack's two robots (serials CONDUIT-01 and CONDUIT-02) as its instances
#   - per robot a cell of its own on a blank background: the node it starts on,
#     a conveyor whose port hands a payload over (the standard transfer protocol)
#     and one whose port takes it (the standard load protocol). A robot's way to
#     its ports never runs through the other's cell, so the two work at once.
#
#     cell | start node  | pick port (node)  | drop port (node)
#     1    | N1 (14, 30) | pl-1-A1 (N2 18,30) | pl-2-A1 (N5 10,30)
#     2    | N3 (14, 10) | pl-3-A1 (N6 18,10) | pl-4-A1 (N7 10,10)
#
#     The two start nodes are linked, so the background is one network.
#
#   - a two-level rack that trades no signals (the standard signal-less protocol,
#     medium NONE), its dock N8 (14, 32.5) off cell 1's start node: ports pl-5-A1
#     (300 mm) and pl-5-A1-L2 (1300 mm). Only a fork works it, so it is the first
#     robot's when the stack runs with -Fork, and no conveyor robot is sent there.
#     The dock stands 2.5 m from N1, past the 1.62 m a robot loaded with -DriveLimits'
#     pallet needs: turning on N1 its fields reach 1.02 m round, and on N8 its body
#     reaches 0.6 m back. Closer, the gate holds the two as one node, and a robot
#     on N8 cuts every way through N1.
#
#   - the payload type pallet, light and smaller than the robots, which the solution
#     declares beside what a switch below adds: the fleet refuses an order for a type
#     that is not declared, and every such order where none is. The orders this script
#     prints carry it, and so do the drills that carry nothing of their own.
#
#   - with -CurveDrill, four corners off a hub CH (19, 20) both start nodes reach,
#     each 10 m east from its start CkA, a 90 degree turn at CkC and 10 m on to CkB,
#     both ways (ADR-096): C1 square, C2 C3 C4 rounded off at 1, 2 and 3 m. A
#     rounding is the editor's, the kernel's exact arc between tangent nodes CkT1
#     and CkT2. C3 and C4 keep the corner node, so the square way through it stays
#     beside the curve for a robot that follows no curve. C2 cannot: its tangent
#     nodes stand 1 m from the corner, short of the 1.08 m two robots need on a
#     link's ends, so the gate would refuse the links to it.
#
#     corner | start CkA | corner CkC | end CkB  | radius | square way kept
#     C1     | (24, 19)  | (34, 19)   | (34, 9)  | square | -
#     C2     | (24, 21)  | (34, 21)   | (34, 31) | 1 m    | no
#     C3     | (22, 17)  | (32, 17)   | (32, 7)  | 2 m    | yes
#     C4     | (22, 23)  | (32, 23)   | (32, 33) | 3 m    | yes
#
#     With them come two wait nodes outside the work area and off every corner's
#     way, W1 (3, 20) off cell 2's start node and W2 (3, 23) off cell 1's, each a
#     dead end: a robot standing idle in the work area that another robot waits on
#     is pushed out of the zone it held (ADR-097), so a robot can stand idle
#     through another's work only at a wait node.
#
#     With -MovedWaitNode, W2 stands 1 m west, at (2, 23): the same node id at
#     other coordinates, the layout the layout rollout drill
#     (deploy/drills/layout_rollout_drill.py) redraws the solution with to see a
#     robot drive by the new one only once it switched it on.
#
#   - with -ShadowDrill, a fork off cell 2's start node N3, outside the work area:
#     N3 to SD0 (12, 3), then two dead-end lanes west that cross at (6.5, 3) with
#     no node there, SD0 - SDA0 (10, 5) - SDA1 (3, 1) and SD0 - SDB0 (10, 1) - SDB1
#     (3, 5). A robot standing on one lane at the crossing is no hold of a robot
#     driving the other, so only the fleet's drive shadow pauses the second as it
#     comes to the crossing (ADR-103): the handover drill
#     (deploy/drills/handover_drill.py --run 3) loses that pause on its way and sees
#     it sent again. Nothing else changes, so a redraw without it gives back the
#     layout drawn before.
#
#   - with -WorkDone wait_node or stay, the site's choice of where a robot done
#     with its work goes (ADR-104): to the nearest free wait node, or it waits
#     where its work ended. The charge seed's one wait node W1 cannot take both
#     robots, and the second, on its way, can find the first standing idle on the
#     only way there; the link loss drill (deploy/drills/link_loss_drill.py)
#     seeds stay and sends its robots to W1 and W2 itself. A live
#     solution takes a new -WorkDone only with -Redraw; left out, the solution
#     keeps what it had.
#
#   - with -SpeedCap on or off, whether the fleet caps a robot held short of
#     another's way so it follows rather than stands (traffic.speed_cap, ADR-103);
#     the rest of the traffic policy as the solution has it. The fleet takes it as
#     the solution starts, so a live solution takes a new one only with -Redraw.
#
#   - with -ChargeDrill, a charger per cell for the charge-end drill (deploy/drills/
#     charge_end_drill.py): a dock off each start node whose port runs the standard
#     charger protocol (medium IR), the wait node W1 a charged robot is sent to, and
#     the site's choice of where a charged robot goes, -WhenDone wait_node or stay
#     (ADR-095). The robots' model declares the IR module and the charge contactor
#     the fleet sends a robot to a direct charger with. A live solution takes a new
#     -WhenDone only with -Redraw. -SecondWaitNode adds the wait node W2 off N1, so
#     each robot has one near its charger and two charged robots do not vie for W1
#     (the fleet restart drill's charge run); the charge-end drill's charged robot
#     goes to W1 only without it.
#
#     cell | charger dock (node) | from
#     1    | K1 (12.5, 31.5)     | N1, north-west: the other three ways are taken
#     2    | K2 (14, 8)          | N3, south
#
#   - with -ScanDrill, what a payload's identity and a transfer stopped midway are
#     drilled with (ADR-115): the payload type drill-tote, tracked and read by its
#     barcode, which the solution declares beside what it had; and at the conveyors
#     and the rack copies of the standard protocols that let a robot finish a
#     transfer from midway (finish_midway), which the standard ones do not. A live
#     solution takes both only with -Redraw. The ports keep the copies after.
#
#   - with -DoorDrill, a door for the door drill (deploy/drills/door_drill.py,
#     ADR-102): a placement pl-8 of two ports running the standard door protocol,
#     W on DW1 (19, 25) and E on DW2 (19, 23), one radio address for both, the
#     links between them the way through the door, driven at 0.3 m/s at most; the
#     door's type opens 1.5 m wide, its leaf 0.2 m deep. A lane DA (19, 27) off
#     cell 1's start node leads to it and DB (19, 19), linked to cell 2's start
#     node, past it; a way round it, DA - R1 (21.5, 25) - R2 (21.5, 21) - DB, is
#     longer.
#
#     node | where     | links to
#     DA   | (19, 27)  | N1, DW1, R1
#     DW1  | (19, 25)  | DA, DW2 (through the door)
#     DW2  | (19, 23)  | DW1 (through the door), DB
#     DB   | (19, 19)  | DW2, R2, N3
#
#   - solution dev-robot-cells on that background with that install and those
#     robots, promoted to live. It takes the fleet install over from the live
#     solution on the same background, which it stops first.
#
# Every step finds what an earlier run made before making it, so running again
# changes nothing. The demo solution is left alone.
#
# A live solution is never drawn again, so one an older seed promoted keeps the
# layout it was promoted with. -Redraw draws it again the way a site would: a
# draft copy under the same name takes this seed's layout and is promoted, which
# stops the live one and retires it. A run that failed part way finds that draft
# and goes on from it.
#
#   powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol
#   powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext
#   powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw
#   powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -CurveDrill
#   powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -DriveLimits
#   powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -ChargeDrill -WhenDone stay
#   powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -DoorDrill
#   powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw -ChargeDrill -SecondWaitNode -ScanDrill
#
# Starting the solution hands the fleet its world (the ports and their protocol
# bodies) and its roster (the robots with their PIO modules). A robot server takes
# a new world only at its start, so restart the stack once the solution first goes
# live. A fleet started later picks this solution at its handover: the install
# carries this host's name, which passes over the solutions that name no install.
# The stack runs its two robots under the ids of the robot instances this script
# makes, which it looks up as it starts: a stack started before they were made runs
# robots Solution does not know, and the script ends by saying so.
# The script ends by printing an order per cell.

param(
    [string]$Solution = "http://127.0.0.1:8080",
    # The developer seat the Solution bootstraps: registering the stand-in fleet
    # package needs the Developer role, the one rung an Administrator does not reach.
    [string]$User = "developer",
    [string]$Password = "developer",
    [switch]$Plaintext,                       # the stack runs with -Plaintext (fleet gRPC over http)
    [switch]$Redraw,                          # promote this seed's layout over a live dev-robot-cells
    [switch]$CurveDrill,                      # add the four corners the curve drill times (below)
    [switch]$DriveLimits,                     # drive facts and the payloads the drive-limits drill carries (below)
    [switch]$ChargeDrill,                     # a charger per cell and the wait node W1 (below)
    [switch]$SecondWaitNode,                  # (with -ChargeDrill) the wait node W2 as well (below)
    [switch]$DoorDrill,                       # a door on a lane off cell 1, and a way round it (below)
    [switch]$ScanDrill,                       # a payload type the robots read, ports that finish a transfer from midway (below)
    [switch]$MovedWaitNode,                   # (with -CurveDrill) W2 1 m west of where it stands (below)
    [switch]$ShadowDrill,                     # two lanes off cell 2 that cross with no node (below)
    [ValidateSet("wait_node", "stay")] [string]$WhenDone = "wait_node", # (with -ChargeDrill) where a charged robot goes
    [ValidateSet("wait_node", "stay")] [string]$WorkDone, # where a robot done with its work goes; left out, as the solution has it
    [ValidateSet("on", "off")] [string]$SpeedCap, # whether the fleet caps a robot held short of another's way; left out, as the solution has it
    [ValidateSet("RF", "IR")] [string]$Medium = "RF"
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$runtime = Join-Path $repo "storages\local-stack"
$otaKey = Join-Path $runtime "ota-signing.key"
$signBin = Join-Path $repo "target\debug\solution-sign-package.exe"
$scheme = if ($Plaintext) { "http" } else { "https" }

$name = "dev-protocol-port"     # the background, model, conveyors and fleet install
$solName = "dev-robot-cells"
# The serials run-local-stack.ps1 looks its two robots' ids up by, in its order.
$robotSerials = @("CONDUIT-01", "CONDUIT-02")
# A cell per robot: where it starts, the port it picks at and the one it drops at.
# Each port's node is a dock off the start node (ADR-094): marked dock and
# no-rotation, driven into forwards and backed out of, both links precise.
$cells = @(
    @{ Start = @{ id = "N1"; x = 14; y = 30 }
       Pick  = @{ node = "N2"; x = 18; y = 30; placement = "pl-1"; unit = "$name-conveyor" }
       Drop  = @{ node = "N5"; x = 10; y = 30; placement = "pl-2"; unit = "$name-conveyor-in" } },
    @{ Start = @{ id = "N3"; x = 14; y = 10 }
       Pick  = @{ node = "N6"; x = 18; y = 10; placement = "pl-3"; unit = "$name-conveyor-2" }
       Drop  = @{ node = "N7"; x = 10; y = 10; placement = "pl-4"; unit = "$name-conveyor-in-2" } }
)
# The rack's dock, north of cell 1's start node, and its two surfaces 0.4 m past
# the contact node at the demo world's rack heights.
$rack = @{ node = "N8"; x = 14; y = 32.5; from = "N1"; placement = "pl-5"; unit = "$name-rack"
           offsets = [ordered]@{ "A1" = @{ x = 400; y = 0; z = 300 }; "A1-L2" = @{ x = 400; y = 0; z = 1300 } } }
# The curve drill's corners (-CurveDrill): where each starts, which way it turns
# (1 = north, -1 = south), the radius it is rounded off at (0 = square) and
# whether a rounded one keeps its corner node.
$curveCorners = @(
    @{ id = "C1"; a = @(24, 19); turn = -1; radius = 0; keep = $true },
    @{ id = "C2"; a = @(24, 21); turn = 1; radius = 1; keep = $false },
    @{ id = "C3"; a = @(22, 17); turn = -1; radius = 2; keep = $true },
    @{ id = "C4"; a = @(22, 23); turn = 1; radius = 3; keep = $true }
)
# The charge drill's chargers (-ChargeDrill): each a dock off its cell's start node,
# the charger 0.7 m past the contact node the way the robot drives in.
$chargers = @(
    @{ node = "K1"; x = 12.5; y = 31.5; from = "N1"; placement = "pl-6"; unit = "$name-charger" },
    @{ node = "K2"; x = 14; y = 8; from = "N3"; placement = "pl-7"; unit = "$name-charger-2" }
)
# The door drill's door (-DoorDrill): a port on each side, both on the door's one
# radio address, the door standing midway between them.
$door = @{ placement = "pl-8"; unit = "$name-door"; comm_id = "DEV-D1"
           sides = @(@{ port = "W"; node = "DW1"; x = 19; y = 25 }, @{ port = "E"; node = "DW2"; x = 19; y = 23 }) }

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
$instance = @(Api GET "/sw-instances?page=0&page_size=100&filter[host_name]=$([Uri]::EscapeDataString($hostName))").items |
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
# Both simulated robots sense the payload they carry, the conveyor always and the
# fork through its lift: the evidence the rack, which trades no signals, rests on.
$sensing = "payload_presence_detection"
$model = Ensure "/robot-models" "name" "$name-amr" @{
    name         = "$name-amr"
    robot_kind   = "amr"
    capabilities = @("navigation", "load_handling", $sensing, $pio)
    width_mm     = 600
    depth_mm     = 900
    drive        = "differential"
    payload_slots = @{ rows = 1; cols = 1; levels = 1; cells = @(@{ id = "A1"; row = 0; col = 0; level = 0 }) }
    # The promotion gate refuses a driving model without deviation limits.
    path_deviation_mm     = 500
    heading_deviation_deg = 45
}
# The model declares what this run's robots are fitted with, no more: the fleet
# raises robot_capability_missing for a declared capability a robot does not
# report, and robot-sim's dev-amr.toml fits no charge contactor. -ChargeDrill
# adds the charger's medium and the contactor: the fleet sends a robot to a direct
# charger only when its roster declares both and the robot reports the contactor
# (a charge drill starts robot-sim on the dev-amr-charge models, and a robot that
# never charges on dev-amr-contactor.toml). The model is the
# one every run of this script shares, so a capability an earlier run declared and
# this one does not is taken off again. Saving the model resyncs the roster of a
# running solution's fleet, so the fleet takes the change at once.
$fitted = @("navigation", "load_handling", $sensing, $pio)
if ($ChargeDrill) { $fitted += @("pio_ir", "charge_contactor") }
$fitted = @($fitted | Select-Object -Unique)
$declared = @($model.capabilities)
$adding = @($fitted | Where-Object { $declared -notcontains $_ })
$dropping = @($declared | Where-Object { $fitted -notcontains $_ })
$noLimits = ($null -eq $model.path_deviation_mm) -or ($null -eq $model.heading_deviation_deg)
if ($adding.Count -or $dropping.Count -or $noLimits) {
    # The update replaces the whole model, so the rest goes back as it was.
    $body = @{}
    foreach ($field in $model.PSObject.Properties) { $body[$field.Name] = $field.Value }
    if ($adding.Count -or $dropping.Count) {
        if ($adding.Count) { Info "declaring that $($model.name) fits $($adding -join ', ')" }
        if ($dropping.Count) { Info "declaring that $($model.name) no longer fits $($dropping -join ', ')" }
        $body.capabilities = $fitted
    }
    if ($noLimits) {
        Info "declaring how far $($model.name) may stray"
        $body.path_deviation_mm = 500
        $body.heading_deviation_deg = 45
    }
    $model = Api PUT "/robot-models/$($model.id)" $body
}
# -DriveLimits: what the drive-limits drill carries (ADR-099). The model's tuning and
# body, so a load's gross mass slows it; a heavy pallet with no number of its own;
# and a drum whose site tag holds the jerk down and declares a band to cross. The
# solution declares both below; a live one takes that only with -Redraw.
$drivePayloads = @()
if ($DriveLimits) {
    Info "giving $($model.name) its drive tuning and body"
    $body = @{}
    foreach ($field in $model.PSObject.Properties) { $body[$field.Name] = $field.Value }
    $body.drive_profile = @{ speed_mps = 1.0; accel_mps2 = 0.6; decel_mps2 = 0.6 }
    $body.body_mass_kg = 300
    $body.max_payload_kg = 400
    $body.support_width_mm = 500
    $body.deck_height_mm = 300
    $body.body_cog_height_mm = 200
    $body.stability_margin = 0.8
    $model = Api PUT "/robot-models/$($model.id)" $body
    $liquid = Ensure "/payload-tags" "name" "drill-liquid" @{
        name = "drill-liquid"
        drive_limits = @{
            limits = @{ accel_mps2 = 0.3; jerk_mps3 = 0.5 }
            bands = @(@{ low_mps = 0.35; high_mps = 0.55; min_accel_mps2 = 0.4 })
        }
    }
    $drivePayloads += Ensure "/payloads" "name" "drill-pallet" @{
        name = "drill-pallet"; weight_kg = 300; length_mm = 1200; width_mm = 800; height_mm = 150
    }
    $drivePayloads += Ensure "/payloads" "name" "drill-drum" @{
        name = "drill-drum"; weight_kg = 150; length_mm = 600; width_mm = 600; height_mm = 900
        tag_ids = @($liquid.id)
    }
    Ok "payloads $(@($drivePayloads | ForEach-Object { $_.name }) -join ', ')"
}
# What an order carries where no drill asks for more.
$pallet = Ensure "/payloads" "name" "pallet" @{
    name = "pallet"; weight_kg = 20; length_mm = 600; width_mm = 400; height_mm = 150
    handling = "standard_single"
}
$scanPayloads = @()
if ($ScanDrill) {
    $scanPayloads += Ensure "/payloads" "name" "drill-tote" @{
        name = "drill-tote"; weight_kg = 5; length_mm = 600; width_mm = 400; height_mm = 300
        instance_tracking = $true; label_rule = "barcode"
    }
    Ok "payload drill-tote is tracked by its barcode"
}
$fleetRobots = foreach ($serial in $robotSerials) {
    $robot = Ensure "/robot-instances" "serial_number" $serial @{ model_id = $model.id; serial_number = $serial }
    if ($robot.model_id -ne $model.id) {
        Die "robot $serial already exists under another model ($($robot.model_id)); give that model $pio or remove the robot"
    }
    Ok "robot $serial ($pio)"
    $robot
}

# --- 3) the conveyors, a protocol port each ----------------------------------------
function StandardProtocol([string]$template) {
    $found = (Api GET "/protocols?page=0&page_size=100&filter[is_system]=true&filter[template]=$template&filter[medium]=$Medium").items |
        Select-Object -First 1
    if (-not $found) { Die "no standard $template protocol for $Medium - the seed migrations did not run" }
    return $found
}
# The copy of $standard that lets a robot finish a transfer from midway (-ScanDrill).
function MidwayProtocol($standard) {
    $copy = "$($standard.name) (finish midway)"
    # A protocol of one's own belongs to an organization.
    $org = Ensure "/organizations" "name" $name @{ name = $name }
    $body = (Api GET "/protocols/$($standard.id)").body
    $body | Add-Member -NotePropertyName finish_midway -NotePropertyValue $true -Force
    # A payload that stops halfway is told by the time of the stage that waits for it.
    foreach ($s in $body.stages) { if ($s.timeout_s -ge 300 -and $s.action -notin @("dock", "undock")) { $s.timeout_s = 30 } }
    return Ensure "/protocols" "name" $copy @{
        name = $copy; organization_id = $org.id; medium = $standard.medium; template = $standard.template
        direction = $standard.direction; active_low = $standard.active_low; body = $body
    }
}
# Has every port of $unit run $protocol, a unit of its organization from then on. The
# update replaces the whole unit.
function RunProtocol($unit, $protocol) {
    $other = @($unit.ports | Where-Object { $_.direct_comm.protocol_id -ne $protocol.id })
    if (-not $other.Count) { return $unit }
    Info "$($unit.name) runs $($protocol.name)"
    foreach ($p in $other) { $p.direct_comm.protocol_id = $protocol.id }
    return Api PUT "/equipments/$($unit.id)" @{
        name = $unit.name; type_id = $unit.type_id; properties = $unit.properties
        capabilities = @($unit.capabilities); organization_id = $protocol.organization_id; ports = @($unit.ports)
    }
}
# Gives each port $offsets names the contact offset it lacks: the promotion gate
# refuses a dock port nobody measured. The update replaces the whole unit, so
# everything else on it, the ports' own values included, goes back as it was.
function MeasurePorts($unit, [Collections.IDictionary]$offsets) {
    $missing = @($unit.ports | Where-Object { $offsets.Contains($_.id) -and -not $_.contact_offset })
    if (-not $missing.Count) { return $unit }
    Info "measuring $($unit.name) port(s) $(($missing | ForEach-Object { $_.id }) -join ', ') from the contact node"
    $ports = foreach ($p in @($unit.ports)) {
        if ($offsets.Contains($p.id) -and -not $p.contact_offset) {
            $p | Add-Member -NotePropertyName contact_offset -NotePropertyValue $offsets[$p.id] -Force
        }
        $p
    }
    return Api PUT "/equipments/$($unit.id)" @{
        name = $unit.name; type_id = $unit.type_id; properties = $unit.properties
        capabilities = @($unit.capabilities); organization_id = $unit.organization_id; ports = @($ports)
    }
}

$transfer = StandardProtocol "transfer"   # the equipment hands the payload over
$load = StandardProtocol "load"           # the equipment takes it
$conveyorType = (Api GET "/equipment-types?page=0&page_size=10&filter[kind]=Conveyor&filter[is_system]=true").items |
    Select-Object -First 1
if (-not $conveyorType) { Die "no standard conveyor type" }
$units = @{}
$commId = 0
foreach ($end in @($cells | ForEach-Object { $_.Pick; $_.Drop })) {
    $protocol = if ($end.placement -in @("pl-1", "pl-3")) { $transfer } else { $load }
    $commId++
    # The load surface 0.4 m past the contact node, where the conveyor reaches, at an
    # assumed belt height.
    $offset = @{ x = 400; y = 0; z = 700 }
    $port = @{ id = "A1"; direct_comm = @{ protocol_id = $protocol.id }; contact_offset = $offset }
    if ($Medium -eq "RF") { $port.comm_id = "DEV-A$commId" }
    $unit = Ensure "/equipments" "name" $end.unit @{ name = $end.unit; type_id = $conveyorType.id; ports = @($port) }
    $unit = MeasurePorts $unit @{ A1 = $offset }
    if ($ScanDrill) { $protocol = MidwayProtocol $protocol; $unit = RunProtocol $unit $protocol }
    $units[$end.placement] = $unit
    Ok "conveyor $($end.unit) ($($unit.id)), port A1 runs $($protocol.name)"
}

# --- 3b) the rack, two levels at one dock ---------------------------------------------
# No standard type is a rack, so the seed keeps its own.
$signalLess = (Api GET "/protocols?page=0&page_size=100&filter[is_system]=true&filter[medium]=NONE").items |
    Select-Object -First 1
if (-not $signalLess) { Die "no standard signal-less protocol - the seed migrations did not run" }
$rackType = Ensure "/equipment-types" "name" $rack.unit @{
    name = $rack.unit; kind = "Rack"
    ports = @{ rows = 1; cols = 1; levels = 2; cells = @(
        @{ id = "A1"; row = 0; col = 0; level = 0 },
        @{ id = "A1-L2"; row = 0; col = 0; level = 1 }) }
}
$rackPorts = foreach ($id in $rack.offsets.Keys) {
    @{ id = $id; direct_comm = @{ protocol_id = $signalLess.id }; contact_offset = $rack.offsets[$id] }
}
$unit = Ensure "/equipments" "name" $rack.unit @{ name = $rack.unit; type_id = $rackType.id; ports = @($rackPorts) }
$unit = MeasurePorts $unit $rack.offsets
if ($ScanDrill) { $signalLess = MidwayProtocol $signalLess; $unit = RunProtocol $unit $signalLess }
$units[$rack.placement] = $unit
Ok "rack $($rack.unit) ($($unit.id)), ports A1 and A1-L2 run $($signalLess.name)"

# --- 3c) the chargers, a port each (-ChargeDrill) --------------------------------------
# The standard charger type has no port cells, so the seed keeps a one-port type.
if ($ChargeDrill) {
    $charging = (Api GET "/protocols?page=0&page_size=100&filter[is_system]=true&filter[template]=charger&filter[medium]=IR").items |
        Select-Object -First 1
    if (-not $charging) { Die "no standard IR charger protocol - the seed migrations did not run" }
    $chargerType = Ensure "/equipment-types" "name" "$name-charger-type" @{
        name = "$name-charger-type"; kind = "Charger"
        spec = @{ charge_models = @($model.id) }
        ports = @{ rows = 1; cols = 1; levels = 1; cells = @(@{ id = "C1"; row = 0; col = 0; level = 0 }) }
    }
    # The charge contacts 0.3 m past the contact node, at floor level.
    $offset = @{ x = 300; y = 0; z = 0 }
    foreach ($c in $chargers) {
        $port = @{ id = "C1"; direct_comm = @{ protocol_id = $charging.id }; contact_offset = $offset }
        $unit = Ensure "/equipments" "name" $c.unit @{ name = $c.unit; type_id = $chargerType.id; ports = @($port) }
        $units[$c.placement] = MeasurePorts $unit @{ C1 = $offset }
        Ok "charger $($c.unit) ($($unit.id)), port C1 runs $($charging.name)"
    }
}

# --- 3d) the door, a port on each side (-DoorDrill) -------------------------------------
# The standard door type has no port cells, so the seed keeps a two-port type. A door
# has one radio, so its two ports share the address. The gate fits the robots to the
# type's envelope: the opening (width) takes the model's 0.6 m, and a robot stopping
# at either side's node, short of it by its arrival radius, stands clear of the leaf
# (depth) by more than half its length.
if ($DoorDrill) {
    if ($Medium -ne "RF") { Die "-DoorDrill seeds the standard radio door: run it with -Medium RF" }
    $doorProtocol = StandardProtocol "door"
    $doorTypeBody = @{
        name = "$name-door-type"; kind = "Door"; width_mm = 1500; depth_mm = 200
        ports = @{ rows = 1; cols = 2; levels = 1; cells = @(
            @{ id = "W"; row = 0; col = 0; level = 0 },
            @{ id = "E"; row = 0; col = 1; level = 0 }) }
    }
    $doorType = Ensure "/equipment-types" "name" "$name-door-type" $doorTypeBody
    if ($doorType.width_mm -ne $doorTypeBody.width_mm -or $doorType.depth_mm -ne $doorTypeBody.depth_mm) {
        Info "giving $($doorType.name) its opening and leaf"
        $doorType = Api PUT "/equipment-types/$($doorType.id)" $doorTypeBody
    }
    $doorPorts = foreach ($side in $door.sides) {
        @{ id = $side.port; direct_comm = @{ protocol_id = $doorProtocol.id }; comm_id = $door.comm_id }
    }
    $units[$door.placement] = Ensure "/equipments" "name" $door.unit @{ name = $door.unit; type_id = $doorType.id; ports = @($doorPorts) }
    Ok "door $($door.unit) ($($units[$door.placement].id)), ports W and E run $($doorProtocol.name)"
}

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

# --- 5) the solution, its layout, robots, promotion ------------------------------------------
# The live solution that holds this host's fleet install, other than this one.
function LiveOwner($exceptId) {
    return @(Api GET "/solutions?page=0&page_size=100&filter[lifecycle]=live").items |
        Where-Object { $_.lifecycle -eq "live" -and $_.fleet_sw_instance_id -eq $instance.id -and $_.id -ne $exceptId } |
        Select-Object -First 1
}

# The solution under this seed's name that is still in use, a retired one never:
# the draft a redraw left before the live one it replaces.
function SeedSolution {
    $q = "page=0&page_size=100&filter[name]=" + [Uri]::EscapeDataString($solName)
    $named = @((Api GET "/solutions?$q").items) | Where-Object { $_.name -eq $solName -and $_.lifecycle -ne "retired" }
    $draft = $named | Where-Object { $_.lifecycle -eq "draft" } | Select-Object -First 1
    if ($draft) { return $draft }
    return $named | Select-Object -First 1
}

$sol = SeedSolution
if ($sol -and $sol.lifecycle -eq "live" -and $Redraw) {
    # The copy runs on no fleet of its own: its promotion takes the live one's.
    Info "copying live $solName into a draft to draw it again"
    $sol = Api POST "/solutions/$($sol.id)/clone" @{ name = $solName }
}
if (-not $sol) {
    $body = @{ name = $solName; map_id = $map.id }
    $owner = LiveOwner $null
    if (-not $owner) {
        $body.fleet_sw_instance_id = $instance.id
    } elseif ($owner.map_id -ne $map.id) {
        Die "the fleet install on $hostName is live for solution $($owner.name) on another background; stop it and give it another install first"
    } else {
        # Promoted on the same background, this one takes the install over (ADR-082).
        Info "solution $($owner.name) holds the fleet install; $solName takes it over when promoted"
    }
    Info "creating solution $solName"
    $sol = Api POST "/solutions" $body
}
if ($sol.lifecycle -ne "live") {
    $nodes = @(); $links = @(); $ports = @(); $equipments = @()
    foreach ($cell in $cells) {
        $start = $cell.Start
        $nodes += @{ id = $start.id; position = @{ x = $start.x; y = $start.y; theta = 0 } }
        foreach ($end in @($cell.Pick, $cell.Drop)) {
            # Away from the start along x: the conveyor 1 m past the contact node.
            $out = [Math]::Sign($end.x - $start.x)
            $nodes += @{ id = $end.node; position = @{ x = $end.x; y = $end.y; theta = 0 }; constraints = @("dock", "no-rotation") }
            $links += @(
                @{ id = "L-$($start.id)-$($end.node)"; from = $start.id; to = $end.node; drive = @{ precise = $true } },
                @{ id = "L-$($end.node)-$($start.id)"; from = $end.node; to = $start.id; drive = @{ orientation = [Math]::PI; precise = $true } }
            )
            $ports += @{
                id = "$($end.placement)-A1"; equip_id = $end.placement; equipment_port_id = "A1"; node_id = $end.node
            }
            $equipments += @{ id = $end.placement; equipment_id = $units[$end.placement].id; pose = @{ x = $end.x + $out; y = $end.y; theta = 0 } }
        }
    }
    # The promotion gate wants one network; the start nodes join the cells, off
    # either robot's way to its own ports.
    $links += @(
        @{ id = "L-N1-N3"; from = "N1"; to = "N3" },
        @{ id = "L-N3-N1"; from = "N3"; to = "N1" }
    )
    # The rack's dock, the same shape as a conveyor's, with a port per level; the
    # rack stands 0.8 m past the contact node.
    $nodes += @{ id = $rack.node; position = @{ x = $rack.x; y = $rack.y; theta = 0 }; constraints = @("dock", "no-rotation") }
    $links += @(
        @{ id = "L-$($rack.from)-$($rack.node)"; from = $rack.from; to = $rack.node; drive = @{ precise = $true } },
        @{ id = "L-$($rack.node)-$($rack.from)"; from = $rack.node; to = $rack.from; drive = @{ orientation = [Math]::PI; precise = $true } }
    )
    foreach ($id in $rack.offsets.Keys) {
        $ports += @{ id = "$($rack.placement)-$id"; equip_id = $rack.placement; equipment_port_id = $id; node_id = $rack.node }
    }
    $equipments += @{ id = $rack.placement; equipment_id = $units[$rack.placement].id; pose = @{ x = $rack.x; y = $rack.y + 0.8; theta = 0 } }
    $both = { param($a, $b) @{ id = "L-$a-$b"; from = $a; to = $b }; @{ id = "L-$b-$a"; from = $b; to = $a } }
    if ($CurveDrill -or $ChargeDrill) {
        $nodes += @{ id = "W1"; position = @{ x = 3; y = 20; theta = 0 }; service_point = $true }
        $links += & $both "N3" "W1"
    }
    if ($CurveDrill -or ($ChargeDrill -and $SecondWaitNode)) {
        # Its way from N1 passes 2.1 m from cell 1's drop dock at N5, 2.0 m moved.
        $w2x = if ($MovedWaitNode) { 2 } else { 3 }
        $nodes += @{ id = "W2"; position = @{ x = $w2x; y = 23; theta = 0 }; service_point = $true }
        $links += & $both "N1" "W2"
    }
    if ($ChargeDrill) {
        # A charger's dock, the same shape as a conveyor's, facing the way in.
        foreach ($c in $chargers) {
            $from = ($nodes | Where-Object { $_.id -eq $c.from }).position
            $heading = [Math]::Atan2($c.y - $from.y, $c.x - $from.x)
            $nodes += @{ id = $c.node; position = @{ x = $c.x; y = $c.y; theta = $heading }; constraints = @("dock", "no-rotation") }
            $links += @(
                @{ id = "L-$($c.from)-$($c.node)"; from = $c.from; to = $c.node; drive = @{ precise = $true } },
                @{ id = "L-$($c.node)-$($c.from)"; from = $c.node; to = $c.from; drive = @{ orientation = [Math]::PI; precise = $true } }
            )
            $ports += @{ id = "$($c.placement)-C1"; equip_id = $c.placement; equipment_port_id = "C1"; node_id = $c.node }
            $pose = @{ x = $c.x + 0.7 * [Math]::Cos($heading); y = $c.y + 0.7 * [Math]::Sin($heading); theta = $heading }
            $equipments += @{ id = $c.placement; equipment_id = $units[$c.placement].id; pose = $pose }
        }
    }
    if ($DoorDrill) {
        $point = { param($id, $x, $y) @{ id = $id; position = @{ x = $x; y = $y; theta = 0 } } }
        $nodes += @(
            (& $point "DA" 19 27), (& $point "DB" 19 19), (& $point "R1" 21.5 25), (& $point "R2" 21.5 21)
        )
        foreach ($side in $door.sides) {
            $nodes += & $point $side.node $side.x $side.y
            $ports += @{ id = "$($door.placement)-$($side.port)"; equip_id = $door.placement; equipment_port_id = $side.port; node_id = $side.node }
        }
        $links += & $both "N1" "DA"
        $links += & $both "DA" "DW1"
        # The gate asks the way through a door to say how fast it is driven (m/s).
        $links += & $both "DW1" "DW2" | ForEach-Object { $_.speed_limit = 0.3; $_ }
        $links += & $both "DW2" "DB"
        $links += & $both "DA" "R1"
        $links += & $both "R1" "R2"
        $links += & $both "R2" "DB"
        $links += & $both "DB" "N3"
        $equipments += @{ id = $door.placement; equipment_id = $units[$door.placement].id; pose = @{ x = 19; y = 24; theta = [Math]::PI / 2 } }
    }
    if ($CurveDrill) {
        $nodes += @{ id = "CH"; position = @{ x = 19; y = 20; theta = 0 } }
        $links += & $both "N1" "CH"
        $links += & $both "N3" "CH"
        $rounded = @()
        foreach ($c in $curveCorners) {
            $k = $c.id; $ax = $c.a[0]; $ay = $c.a[1]; $cx = $ax + 10; $by = $ay + 10 * $c.turn
            $out = $c.turn * [Math]::PI / 2
            $nodes += @(
                @{ id = "${k}A"; position = @{ x = $ax; y = $ay; theta = 0 } },
                @{ id = "${k}B"; position = @{ x = $cx; y = $by; theta = $out } }
            )
            if ($c.keep) { $nodes += @{ id = "${k}C"; position = @{ x = $cx; y = $ay; theta = 0 } } }
            $links += & $both "CH" "${k}A"
            if ($c.radius -eq 0) {
                $links += & $both "${k}A" "${k}C"
                $links += & $both "${k}C" "${k}B"
            } else {
                $rounded += @{ id = $k; x = $cx; y = $ay; heading_in = 0; heading_out = $out; radius = $c.radius; transition = 0; keep = $c.keep }
            }
        }
        if ($rounded.Count) {
            $text = (ConvertTo-Json -InputObject @($rounded) -Depth 5 -Compress) | node (Join-Path $PSScriptRoot "drills\curve_corners.mjs")
            if ($LASTEXITCODE -ne 0) { Die "the curve kernel did not round the corners" }
            # Windows PowerShell hands a JSON array on as one object; indexing it reaches each curve.
            $curves = $text | ConvertFrom-Json
            for ($i = 0; $i -lt $rounded.Count; $i++) {
                $c = $rounded[$i]; $k = $c.id; $s = $curves[$i].setback
                # The editor's tangent nodes: where the curve meets each link, facing along it.
                $nodes += @(
                    @{ id = "${k}T1"; position = @{ x = $c.x - $s; y = $c.y; theta = 0 } },
                    @{ id = "${k}T2"; position = @{ x = $c.x; y = $c.y + $s * [Math]::Sign($c.heading_out); theta = $c.heading_out } }
                )
                $links += & $both "${k}A" "${k}T1"
                $links += & $both "${k}T2" "${k}B"
                if ($c.keep) {
                    $links += & $both "${k}T1" "${k}C"
                    $links += & $both "${k}C" "${k}T2"
                }
                $links += @{ id = "L-${k}T1-${k}T2"; from = "${k}T1"; to = "${k}T2"; trajectory = $curves[$i].trajectory }
                $links += @{ id = "L-${k}T2-${k}T1"; from = "${k}T2"; to = "${k}T1"; trajectory = $curves[$i].reversed }
            }
        }
    }
    if ($ShadowDrill) {
        # A fork off cell 2's start node, outside the work area: from SD0 two
        # dead-end lanes run west and cross at (6.5, 3) with no node there, SDA from
        # north to south and SDB from south to north. A robot standing on one lane
        # at the crossing is no hold of a robot driving the other: the drive shadow
        # alone keeps them apart (ADR-103). The lanes do not meet again, for a robot
        # inside a lane holds all of it both ways, and lanes joined at their far
        # ends would run as one. Their ends stand 4 m apart, past what traffic must
        # hold as one node.
        $point = { param($id, $x, $y) @{ id = $id; position = @{ x = $x; y = $y; theta = 0 } } }
        $nodes += @(
            (& $point "SD0" 12 3),
            (& $point "SDA0" 10 5), (& $point "SDA1" 3 1),
            (& $point "SDB0" 10 1), (& $point "SDB1" 3 5)
        )
        # SDB is driven at 0.05 m/s: a robot sent along it that does not hear the
        # fleet's pause for longer than its link takes to drop still stands over
        # 2 m from a robot stopped on SDA short of the crossing when it hears
        # again, far enough for either to turn and leave the lanes after.
        $links += & $both "N3" "SD0"
        $links += & $both "SD0" "SDA0"
        $links += & $both "SDA0" "SDA1"
        $links += & $both "SD0" "SDB0"
        $links += & $both "SDB0" "SDB1" | ForEach-Object { $_.speed_limit = 0.05; $_ }
    }
    Api PUT "/solutions/$($sol.id)/overlay" @{ data = @{
        zones = @(@{ id = "z1"; name = "work-area"; taxonomy = "work"; polygon = @(@(6, 6), @(22, 6), @(22, 34), @(6, 34)) })
        nodes = $nodes
        links = $links
        ports = $ports
        equipments = $equipments
    } } | Out-Null
    Api PUT "/solutions/$($sol.id)/robot-assignments" @{
        robot_assignments = @(@{ model_id = $model.id; instances = @($fleetRobots | ForEach-Object { $_.id }) })
    } | Out-Null
    $s = Api GET "/solutions/$($sol.id)"
    # The pallet goes last: a drill that takes the first type declared gets its own.
    $payloadIds = if ($DriveLimits) { @($drivePayloads | ForEach-Object { $_.id }) } else { @($s.payload_ids) }
    $payloadIds = @(@($payloadIds) + @($scanPayloads | ForEach-Object { $_.id }) + @($pallet.id) | Where-Object { $_ } | Select-Object -Unique)
    $declaring = $DriveLimits -or $ScanDrill -or (@($s.payload_ids) -notcontains $pallet.id)
    if ($declaring -or $ChargeDrill -or $WorkDone -or $SpeedCap) {
        # The definition is replaced whole: the rest goes back as read.
        $policy = $s.policy_json
        if ($ChargeDrill -or $WorkDone -or $SpeedCap) {
            # Where a charged robot goes (ADR-095) and where one done with its work
            # goes (ADR-104); the rest of the policy as it was.
            $merged = [ordered]@{}
            if ($policy) { foreach ($field in $policy.PSObject.Properties) { $merged[$field.Name] = $field.Value } }
            if ($ChargeDrill) { $merged.charge = @{ when_done = $WhenDone } }
            if ($WorkDone) { $merged.work = @{ when_done = $WorkDone } }
            if ($SpeedCap) {
                $traffic = [ordered]@{}
                if ($merged.traffic) { foreach ($field in $merged.traffic.PSObject.Properties) { $traffic[$field.Name] = $field.Value } }
                $traffic.speed_cap = $SpeedCap
                $merged.traffic = $traffic
            }
            $policy = $merged
        }
        Api PUT "/solutions/$($sol.id)" @{
            name = $s.name
            robot_assignments = $s.robot_assignments
            policy_json = $policy
            sw_package_ids = $s.sw_package_ids
            work_instruction_ids = @($s.work_instruction_ids)
            job_template_ids = @($s.job_template_ids)
            payload_ids = $payloadIds
            organization_id = $s.organization_id
            sim_order_sw_instance_id = $s.sim_order_sw_instance_id
            sim_robot_sw_instance_id = $s.sim_robot_sw_instance_id
        } | Out-Null
        if ($declaring) { Info "$solName declares $($payloadIds.Count) payload(s)" }
        if ($ChargeDrill) { Info "$solName sends a charged robot to: $WhenDone" }
        if ($WorkDone) { Info "$solName sends a robot done with its work to: $WorkDone" }
        if ($SpeedCap) { Info "$solName has the fleet's speed cap $SpeedCap" }
    }
    # The live solution this one displaces lets go of the fleet first: it drains its
    # work and the fleet releases it.
    $owner = LiveOwner $sol.id
    if ($owner -and $owner.state -ne "Stopped") {
        Info "stopping $($owner.name), which holds the fleet"
        Api POST "/solutions/$($owner.id)/stop" @{} | Out-Null
        for ($i = 0; $i -lt 120; $i++) {
            $owner = Api GET "/solutions/$($owner.id)"
            if ($owner.state -eq "Stopped") { break }
            Start-Sleep -Milliseconds 500
        }
        if ($owner.state -ne "Stopped") { Die "$($owner.name) did not stop within 60 s (state $($owner.state)) - see fleet.log" }
    }
    Info "promoting $solName"
    $promoted = Api POST "/solutions/$($sol.id)/promote" @{}
    # Only a blocking check holds the promotion; an advisory one is shown and passes.
    $failed = @($promoted.gate.checks) | Where-Object { $_.status -eq "failed" }
    foreach ($c in @($failed | Where-Object { $_.severity -ne "blocking" })) {
        Info "advisory: $($c.key): $($c.detail)"
    }
    if (-not $promoted.promoted) {
        $blocking = @($failed | Where-Object { $_.severity -eq "blocking" } | ForEach-Object { "$($_.key): $($_.detail)" })
        Die "promotion gate refused on $($blocking.Count) blocking check(s): $($blocking -join '; ')"
    }
    $sol = Api GET "/solutions/$($sol.id)"
}
if ($sol.state -notlike "Running*") {
    Info "starting $solName"
    Api POST "/solutions/$($sol.id)/start" @{} | Out-Null
}
Ok "solution $solName ($($sol.id)) is live and started"

# --- what to run next -------------------------------------------------------------------------
$tls = if ($Plaintext) { "-plaintext" } else {
    "-cacert deploy/certs/ca.crt -cert deploy/certs/order-client.crt -key deploy/certs/order-client.key"
}
Write-Host ""
Write-Host "Restart the stack once the solution first goes live (-Stop, then -Conduit again): a"
Write-Host "robot server takes a new world only at its start. Then an order per cell, a pick"
Write-Host "at its transfer port and a drop at its load port:"
foreach ($cell in $cells) {
    $from = "$($cell.Pick.placement)-A1"; $to = "$($cell.Drop.placement)-A1"
    $order = '{"order_source":"MES","envelope":{"message_id":"' + [guid]::NewGuid() + '"},' +
        '"source_zone_id":"' + $from + '","dest_zone_id":"' + $to + '","payload_type":"pallet",' +
        '"steps":[{"kind":"STEP_PICK","target":"' + $from + '"},{"kind":"STEP_DROP","target":"' + $to + '"}]}'
    Write-Host "  grpcurl $tls -import-path proto -proto order.proto -d '$order' 127.0.0.1:21061 probe.order.OrderService/SubmitOrder"
}
Write-Host "With -Fork, the first robot's order picks at the rack's lower level and drops at its upper one"
Write-Host "(deploy/drills/robot_sim_orders.py --fork)."
Write-Host "Watch storages/local-stack/fleet.log and robot-sim.log."
# The fleet gives a robot instance's name and declarations to the robot of its id alone.
$robotsFile = Join-Path $runtime "stack.robots"
$running = @(if (Test-Path $robotsFile) { Get-Content $robotsFile | Where-Object { $_ } })
$made = @($fleetRobots | ForEach-Object { $_.id })
if ($running.Count -gt 0 -and (Compare-Object $running $made)) {
    Write-Host ""
    Write-Host "[seed] START THE STACK AGAIN before any order or drill (-Stop, then the same start command)." -ForegroundColor Yellow
    Write-Host "[seed] Its robots run as $($running -join ', ')" -ForegroundColor Yellow
    Write-Host "[seed] and Solution's $($robotSerials -join ', ') are $($made -join ', '): until then no robot of the fleet has these names." -ForegroundColor Yellow
}
