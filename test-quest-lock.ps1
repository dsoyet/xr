#requires -Version 7.4
param([string]$Case, [string]$Directory)
$ErrorActionPreference = 'Stop'

if ($Case) {
    # Exercise the real kernel object with isolated crash records and no ADB.
    $env:TMP = $env:TEMP = $Directory
    $env:ANDROID_SERIAL = 'offline'
    function adb {
        switch ($args -join ' ') {
            '-s usb shell getprop ro.serialno' { 'mockA' }
            '-s wifi shell getprop ro.serialno' { 'mockA' }
            '-s other shell getprop ro.serialno' { 'mockB' }
            '-s offline shell getprop ro.product.model' { 'Quest 3' }
            '-s offline shell getprop ro.product.device' { 'eureka' }
            '-s offline shell getprop ro.product.manufacturer' { 'Oculus' }
            '-s offline shell dumpsys window' { 'mCurrentFocus=Window{0 com.oculus.vrshell/.Home}' }
            '-s offline shell ps -A -o NAME' { 'system_server' }
            '-s offline forward --list' { if ($Case -eq 'busy') { 'offline tcp:4567 tcp:8720' } }
            default {
                if (($args -join ' ') -notmatch 'shell (getprop |pm list packages |if \[ -e )') {
                    throw "Unexpected ADB operation $args"
                }
            }
        }
    }
    if ($Case -in 'usb','wifi','other') {
        & "$PSScriptRoot/quest-test.ps1" -Device $Case -Project look -Action {
            if ($Case -eq 'usb') {
                Set-Content "$Directory/mobile" 'held'
                while (!(Test-Path "$Directory/free")) { Start-Sleep -Milliseconds 25 }
            } elseif ($Case -eq 'wifi' -and !(Test-Path "$Directory/free")) {
                throw 'Overlapping transports'
            }
            Write-Host 'action complete'
        }
        return
    }
    if ($Case -eq 'timeout') { $env:QUEST3_TEST_TIMEOUT_SECONDS = '1' }
    & "$PSScriptRoot/quest-test.ps1" $Case {
        if (Test-Path "$Directory/inside") { throw 'Overlapping actions' }
        if ($Case -eq 'hold') {
            Set-Content "$Directory/inside" 'held'
            while (!(Test-Path "$Directory/resume")) { Start-Sleep -Milliseconds 25 }
            Remove-Item "$Directory/inside"
        } elseif ($Case -eq 'crash') {
            Set-Content "$Directory/ready" 'held'
            Start-Sleep -Seconds 30
        } elseif ($Case -eq 'fail') {
            throw 'Simulated failure'
        } elseif ($Case -eq 'nested') {
            try {
                & "$PSScriptRoot/quest-test.ps1" inner { throw 'Unexpected nested action' }
            } catch {
                if ($_.Exception.Message -notlike 'Nested Quest test*') { throw }
                Write-Host 'nested rejected'
            }
        }
        Write-Host 'action complete'
    }
    return
}

$Directory = [IO.Directory]::CreateTempSubdirectory('xr-lock-').FullName
$workers = @{}
function Start-Worker($id) {
    $workers[$id] = Start-Process pwsh -WindowStyle Hidden -PassThru -ArgumentList @(
        '-NoProfile', '-File', ('"{0}"' -f $PSCommandPath), $id, ('"{0}"' -f $Directory)
    ) -RedirectStandardOutput "$Directory/$id.out" -RedirectStandardError "$Directory/$id.err"
}
function Wait-Output($file, $pattern) {
    $limit = [DateTime]::UtcNow.AddSeconds(8)
    while (!(Test-Path "$Directory/$file") -or !(Select-String -Path "$Directory/$file" -Pattern $pattern)) {
        if ([DateTime]::UtcNow -gt $limit) { throw "Missing $pattern in $file" }
        Start-Sleep -Milliseconds 25
    }
}
function Assert-Worker($id, $pattern, $failure = $false) {
    $process = $workers[$id]
    if (!$process.WaitForExit(10000)) { throw "$id did not exit" }
    $output = Get-Content -Raw "$Directory/$id.out"
    $errorText = Get-Content -Raw "$Directory/$id.err"
    if (($process.ExitCode -ne 0) -ne $failure -or "$output $errorText" -notmatch $pattern -or
        ($failure -eq [bool]($output -match 'action complete')) -or
        ($id -ne 'timeout' -and $output -notmatch ' released ')) {
        throw "$id failed. $output $errorText"
    }
    Write-Host "$id OK"
}
try {
    Start-Worker usb
    Wait-Output mobile held
    Start-Worker wifi
    Wait-Output wifi.out ' waiting '
    Start-Worker other
    Assert-Worker other 'Android-mockB-Test'
    Set-Content "$Directory/free" 'release'
    Assert-Worker usb 'Android-mockA-Test'
    Assert-Worker wifi 'Android-mockA-Test'
    if ($env:XR_MOBILE_ONLY) { return }
    Start-Worker hold
    Wait-Output inside held
    Start-Worker wait
    Wait-Output wait.out ' waiting '
    Start-Worker timeout
    Assert-Worker timeout ' timeout ' $true
    if (Select-String -Path "$Directory/wait.out" -Pattern ' acquired ') { throw 'Concurrent owner' }
    Set-Content "$Directory/resume" 'release'
    Assert-Worker hold 'action complete'
    Assert-Worker wait 'action complete'
    Start-Worker fail
    Assert-Worker fail 'Simulated failure' $true
    Start-Worker nested
    Assert-Worker nested 'nested rejected'
    Start-Worker crash
    Wait-Output ready held
    Start-Worker busy
    Wait-Output busy.out ' waiting '
    Stop-Process -InputObject $workers.crash -Force
    Assert-Worker busy '(?s)abandoned.*Quest resources need review' $true
    Start-Worker recover
    Assert-Worker recover 'Checking resources read-only'
    if (Test-Path "$Directory/Quest3-XR-Test.owner") { throw 'Crash record remains' }
} finally {
    foreach ($process in $workers.Values) {
        if (!$process.HasExited) { $process.Kill() }
        $process.WaitForExit()
        $process.Dispose()
    }
    Remove-Item -LiteralPath $Directory -Recurse -Force
}
