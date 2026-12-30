#requires -Version 7.4
param([switch]$InstallOnly)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$serial = $env:ANDROID_SERIAL ?? '2G0YC5ZHB902K7'
$package = 'com.dsoyet.xr.m0.test'
$meta = Join-Path $env:XDG_DATA_HOME 'metavr/bin/metavr.exe'
$property = 'debug.oculus.experimentalEnabled'

function Invoke-QuestAdb {
    adb -s $serial @args
}

function Invoke-OperatorTool($tool, $params = '{}') {
    $reply = & $meta --json xroperator call $tool --port $port --args $params | ConvertFrom-Json
    if ($reply.isError -or !$reply.content) { throw "$tool failed: $($reply.content.text)" }
    $reply.content[0].text | Set-Content "$evidence/$tool.json"
    $reply.content[0].text | ConvertFrom-Json
}

function Get-TriangleColors($name) {
    $path = "$evidence/$name.png"
    $capture = & $meta --device $serial --json capture screenshot --method metacam -o $path | ConvertFrom-Json
    if ($capture.method_used -ne 'metacam') { throw 'MetaCam required' }
    $image = [System.Drawing.Bitmap]::new($path)
    try {
        # Sample the three colored regions inside the triangle, away from its edges.
        foreach ($point in @(@(0.51,0.34), @(0.41,0.54), @(0.61,0.54))) {
            $pixel = $image.GetPixel($image.Width * $point[0], $image.Height * $point[1])
            $pixel.ToArgb().ToString('X8').Substring(2)
        }
    } finally { $image.Dispose() }
}

if (!$InstallOnly) { task build:xr-test }
& "$PSScriptRoot/quest-test.ps1" XR -Device $serial -Action {
    if ((Invoke-QuestAdb shell getprop ro.serialno) -ne '2G0YC5ZHB902K7') { throw 'Unexpected Quest' }
    Invoke-QuestAdb install -r dist/xr-test.apk
    if ($InstallOnly) { return }
    $evidence = New-Item -ItemType Directory "dist/xr-$(Get-Date -Format yyyyMMdd-HHmmss)"
    Write-Host "Evidence: $evidence"
    $old = [string](Invoke-QuestAdb shell getprop $property)
    $port = $null
    $driving = $false
    try {
        if ($old -ne '1') { Invoke-QuestAdb shell setprop $property 1 }
        Invoke-QuestAdb shell am force-stop $package
        Invoke-QuestAdb shell am start -W -n "$package/android.app.NativeActivity"
        $appId = Invoke-QuestAdb shell pidof $package
        if (!$appId) { throw 'Test process missing' }
        $port = Invoke-QuestAdb forward tcp:0 tcp:8720
        $server = & $meta --json xroperator detect --port $port | ConvertFrom-Json
        if (!$server.server_active -or !$server.can_drive_input -or
            'openxr_set_controller_input' -notin $server.tools.name) { throw 'Operator input unavailable' }
        $session = Invoke-OperatorTool openxr_get_session_info
        if ($session.state.name -ne 'XR_SESSION_STATE_FOCUSED') { throw 'Session lacks focus' }

        $before = Get-TriangleColors before
        $driving = $true
        $press = Invoke-OperatorTool openxr_set_controller_input '{"hand":"right","component":"Trigger","value":1.0}'
        if (!$press.success) { throw 'Trigger failed' }
        $after = Get-TriangleColors after
        $events = Invoke-QuestAdb logcat -d --pid=$appId -s XRM0 AgenticXR |
            Select-String 'Successfully set controller input|Right trigger pressed' |
            ForEach-Object Line
        $events | Set-Content "$evidence/input.log"
        if (($events -join "`n") -notmatch 'Successfully set controller input: hand=right, component=Trigger, value=1\.0+\n.*Right trigger pressed, green=true' -or
            @($events -match 'Right trigger pressed').Count -ne 1) { throw 'Trigger transition missing or ambiguous' }

        for ($i = 0; $i -lt 3; $i++) {
            $rgb = [System.Drawing.ColorTranslator]::FromHtml("#$($before[$i])")
            $channels = @($rgb.R, $rgb.G, $rgb.B)
            $green = [System.Drawing.ColorTranslator]::FromHtml("#$($after[$i])")
            if ($channels[$i] -lt 160 -or $channels[$i] -lt 40 + [Math]::Max($channels[($i+1)%3], $channels[($i+2)%3]) -or
                $green.G -lt 200 -or $green.R -gt 50 -or $green.B -gt 50) {
                throw "Unexpected MetaCam samples: $before -> $after"
            }
        }
    } finally {
        try {
            if ($driving) { $null = Invoke-OperatorTool openxr_release_input_devices }
        } finally {
            try { Invoke-QuestAdb shell am force-stop $package } finally {
                try { if ($port) { Invoke-QuestAdb forward --remove "tcp:$port" } } finally {
                    if ($old -ne '1') { Invoke-QuestAdb shell "setprop $property '$old'" }
                }
            }
        }
    }

    [ordered]@{
        result = 'pass'
        operator = $server.server_info.name
        can_drive_input = $server.can_drive_input
        session = $session.state.name
        trigger = $press.success
        metacam_before = $before
        metacam_after = $after
    } | ConvertTo-Json | Tee-Object "$evidence/result.json"
}
