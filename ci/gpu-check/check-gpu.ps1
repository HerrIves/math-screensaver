# Compares the original, the shared and the specialized ribbon program on the
# graphics cards of this computer. Off screen, no window, nothing is installed.
# Windows PowerShell 5.1. Writes results.txt next to this file.
param([string[]]$Api = @('vulkan', 'dx12'))
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$program = Join-Path $here 'trial-tests.exe'
$results = Join-Path $here 'results.txt'
$raw = Join-Path $here 'raw'
New-Item -ItemType Directory -Force $raw | Out-Null
$invariant = [Globalization.CultureInfo]::InvariantCulture
Set-Content $results 'MathSaver ribbon program check' -Encoding utf8
function Write-Result($text) { Write-Host $text; Add-Content $results $text -Encoding utf8 }
Write-Result ('revision ' + (Get-Content (Join-Path $here 'REVISION.txt') -Raw).Trim())
Write-Result ('program sha256 ' + (Get-FileHash $program -Algorithm SHA256).Hash.ToLower())
Write-Result ('system ' + [Environment]::OSVersion.VersionString)

function Invoke-Check($api, $power, $filter, $extra, $file) {
    $env:WGPU_BACKEND = $api
    $env:WGPU_POWER_PREF = $power
    # cmd joins both streams; PowerShell 5.1 would turn stderr into errors.
    & cmd.exe /d /c "`"`"$program`" $filter $extra --nocapture --test-threads=1 > `"$file`" 2>&1`""
    $script:code = $LASTEXITCODE
}
function Get-Adapter($file) {
    $line = Select-String -Path $file -Pattern 'RIBBON adapter=AdapterInfo' | Select-Object -First 1
    if (-not $line) { return $null }
    $m = [regex]::Match($line.Line, 'name: "([^"]*)".*device_type: (\w+), driver: "([^"]*)", driver_info: "([^"]*)", backend: (\w+)')
    [pscustomobject]@{ Name = $m.Groups[1].Value; Type = $m.Groups[2].Value; Driver = ($m.Groups[3].Value + ' ' + $m.Groups[4].Value).Trim(); Backend = $m.Groups[5].Value }
}

$worst = 0
foreach ($api in $Api) {
    $seen = @()
    foreach ($power in 'high', 'low') {
        $file = Join-Path $raw "$api-$power-pictures.txt"
        Write-Host "Checking $api, $power-power graphics card. Up to three minutes ..."
        # A quick question first: which card is this?
        Invoke-Check $api $power 'automatic_camera_flights' '' $file
        $card = Get-Adapter $file
        if (-not $card) { Write-Result "`r`n== $api ${power}: no graphics card for this API"; Remove-Item $file; continue }
        if ($seen -contains $card.Name) { Remove-Item $file; continue }
        $seen += $card.Name
        $physical = $card.Type -ne 'Cpu' -and $card.Name -notmatch 'llvmpipe|SwiftShader|Basic Render|WARP|Paravirtual|Virtual'
        $kind = if ($physical) { 'PHYSICAL' } else { 'NOT A PHYSICAL GRAPHICS CARD, does not count' }
        Write-Result "`r`n== $($card.Backend) | $($card.Name) | $($card.Type) | driver $($card.Driver) | $kind"
        if (-not $physical) { $worst = [Math]::Max($worst, 2); continue }
        Invoke-Check $api $power 'ribbon_picture_tests::' '' $file
        $verdict = $script:code
        $text = [IO.File]::ReadAllText($file)
        foreach ($pair in 'original_to_shared', 'original_to_specialized', 'shared_to_specialized') {
            $frames = 0; $same = 0; $outside = 0; $max = 0; $share = 0.0
            foreach ($m in [regex]::Matches($text, "PIXELS [^\r\n]*?${pair}: Difference \{ lit: (\d+), max: (\d+), count: (\d+)")) {
                $lit = [double]$m.Groups[1].Value; $d = [int]$m.Groups[2].Value; $n = [double]$m.Groups[3].Value
                $frames++; if ($n -eq 0) { $same++ }
                if ($d -gt 1 -or $n * 1000 -gt $lit * 3) { $outside++ }
                $max = [Math]::Max($max, $d); $share = [Math]::Max($share, 100 * $n / ($lit * 3))
            }
            Write-Result ([string]::Format($invariant, 'PICTURES {0,-24} frames {1}, identical {2}, outside the limit {3}, largest difference {4}/255, largest share {5:0.0000}%', $pair, $frames, $same, $outside, $max, $share))
        }
        foreach ($line in Select-String -Path $file -Pattern '^test result') { Write-Result $line.Line }
        $word = if ($verdict -eq 0) { 'PASSED' } else { 'FAILED' }
        Write-Result "PICTURES $word (exit code $verdict)"
        if ($verdict -ne 0) { $worst = [Math]::Max($worst, 1) }
        $file = Join-Path $raw "$api-$power-time.txt"
        Invoke-Check $api $power 'specialized_ribbon_gpu_time' '--ignored' $file
        Write-Result 'GPU TIME, shared -> specialized, off screen (not energy)'
        foreach ($line in Select-String -Path $file -Pattern '^TIME ') { Write-Result ('  ' + $line.Line) }
        if ($script:code -ne 0) { Write-Result "GPU TIME failed, see $file" }
    }
}
Write-Host "`nDone. Please send results.txt. If something FAILED, also send the folder raw."
exit $worst
