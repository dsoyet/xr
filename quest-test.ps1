#requires -Version 7.4
# One synchronous action including cleanup per physical device.
[CmdletBinding(DefaultParameterSetName='Script')]
param(
    [Parameter(Mandatory, Position=0)]
    [ValidatePattern('^[\w.-]+$')]
    [string]$Project,

    [Parameter(Mandatory, ParameterSetName='Script', Position=1)]
    [scriptblock]$Action,

    [Parameter(Mandatory, ParameterSetName='Process')]
    [string]$Executable,

    [Parameter(ParameterSetName='Process', ValueFromRemainingArguments)]
    [string[]]$Arguments,

    [ValidatePattern('^[a-zA-Z0-9._:-]+$')] [string]$Device,
    [ValidateRange(0, 2147483)]
    [int]$TimeoutSeconds = ($env:QUEST3_TEST_TIMEOUT_SECONDS ?? 300)
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if (!$IsWindows) { throw 'Quest tests require Windows' }
if ($env:QUEST3_TEST_OWNER) { throw 'Nested Quest test. Call the device step directly inside the outer action.' }

$key = 'Quest3-XR-Test'
if ($Device) {
    # Only identity queries may precede acquisition. Never use a transport ID as a lock key.
    $physicalSerial = adb -s $Device shell getprop ro.serialno
    if (!$physicalSerial -or $physicalSerial -notmatch '^[a-zA-Z0-9_-]+$' -or $physicalSerial -eq 'unknown') {
        throw 'No stable device identity'
    }
    if ((adb -s $Device shell getprop ro.product.device) -ne 'eureka') {
        $key = "Android-$physicalSerial-Test"
    }
}
$name = "Global\$key"
# The kernel forgets abandonment when the last handle closes. Keep a crash
# witness in the CS64 test account's temp directory, never a second lock.
$witness = Join-Path ([IO.Path]::GetTempPath()) "$key.owner"
function Write-LockStatus($state) {
    Write-Host "$([DateTime]::UtcNow.ToString('o')) $name project=$Project pid=$PID $state wait_ms=$($timer.ElapsedMilliseconds)"
}

function Assert-QuestIdle {
    $previous = if (Test-Path -LiteralPath $witness) { [IO.File]::ReadAllText($witness) }
    Write-Warning "Interrupted Quest test ($previous). Checking resources read-only."
    $target = if ($Device) { $Device } else { $env:ANDROID_SERIAL }
    if (!$target) { throw 'Set ANDROID_SERIAL for recovery' }
    if (!$target -or (adb -s $target shell getprop ro.product.model) -ne 'Quest 3' -or
        (adb -s $target shell getprop ro.product.device) -ne 'eureka' -or
        (adb -s $target shell getprop ro.product.manufacturer) -ne 'Oculus') {
        throw 'Cannot verify the Quest 3 after interruption'
    }
    $focus = adb -s $target shell dumpsys window | Select-String 'mCurrentFocus=Window'
    $forwards = adb -s $target forward --list
    $packages = adb -s $target shell pm list packages com.dsoyet
    $processes = adb -s $target shell ps -A -o NAME
    $experimental = adb -s $target shell getprop debug.oculus.experimentalEnabled
    $gallery = adb -s $target shell getprop log.tag.GalleryXR
    $jar = adb -s $target shell 'if [ -e /data/local/tmp/look-quest-codecs.jar ]; then echo occupied; fi'
    if ($null -ne $previous) {
        if ($previous -notmatch '^(\d+) [\w.-]+$') { throw "Review invalid witness $witness" }
        if (Get-CimInstance Win32_Process -Filter "ParentProcessId=$($Matches[1])") {
            throw "Previous test still has child processes. Review $witness"
        }
    }
    if (!$focus -or ($focus -notmatch ' com\.oculus\.(vrshell|systemux|shellenv|panelapp\.[\w.]+)/') -or
        ($forwards -match 'tcp:8720\b') -or $experimental -or $gallery -or $jar -or
        ($packages -match '^package:com\.dsoyet\.(look|physics)\.test$') -or
        !$processes -or ($processes -match '^com\.dsoyet\..*\.test\b')) {
        throw "Quest resources need review. Preserve existing state and inspect $witness"
    }
}

$mutex = [Threading.Mutex]::new($false, $name)
$timer = [Diagnostics.Stopwatch]::StartNew()
$held = $false
$abandoned = $false
try {
    Write-LockStatus waiting
    try {
        # Short waits allow PowerShell to handle cancellation promptly.
        do {
            $left = [Math]::Max(0L, 1000L * $TimeoutSeconds - $timer.ElapsedMilliseconds)
            $held = $mutex.WaitOne([int][Math]::Min(200L, $left))
        } until ($held -or $timer.ElapsedMilliseconds -ge 1000L * $TimeoutSeconds)
    } catch [Threading.AbandonedMutexException] {
        $held = $abandoned = $true
        Write-LockStatus abandoned
    }
    $timer.Stop()
    if (!$held) {
        Write-LockStatus timeout
        throw [TimeoutException]::new("Timed out waiting for $name")
    }
    Write-LockStatus acquired
    if ($Device) {
        if ((adb -s $Device shell getprop ro.serialno) -cne $physicalSerial) { throw 'Device changed' }
    }
    if ($abandoned -or (Test-Path -LiteralPath $witness)) {
        if ($key -eq 'Quest3-XR-Test') { Assert-QuestIdle }
        elseif (Test-Path -LiteralPath $witness) {
            $owner = [IO.File]::ReadAllText($witness)
            if ($owner -notmatch '^(\d+) [\w.-]+$' -or
                (Get-CimInstance Win32_Process -Filter "ParentProcessId=$($Matches[1])")) {
                throw "Review interrupted Android worker in $witness"
            }
        }
    }
    [IO.File]::WriteAllText($witness, "$PID $Project")
    if ($key -eq 'Quest3-XR-Test') { $env:QUEST3_TEST_OWNER = "$PID" }
    if ($Action) { & $Action } else { & $Executable @Arguments }
    Remove-Item -LiteralPath $witness
} finally {
    try {
        if ($held) {
            if ($key -eq 'Quest3-XR-Test') { $env:QUEST3_TEST_OWNER = $null }
            $mutex.ReleaseMutex()
            Write-LockStatus released
        }
    } finally { $mutex.Dispose() }
}
