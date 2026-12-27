# Optional owner-triggered paired capture benchmark. No install or networking.
# Use only binaries permitted by your security software; never restore quarantined files.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Baseline,
    [Parameter(Mandatory=$true)][string]$Candidate,
    [ValidateRange(24,120)][int]$Frames = 120,
    [switch]$FullHd,
    [string]$Output = "MathSaver-native-paired.json"
)
$ErrorActionPreference = 'Stop'
$basePath = (Resolve-Path -LiteralPath $Baseline).Path
$candidatePath = (Resolve-Path -LiteralPath $Candidate).Path
$workloads = @(
    @{Name='Trefoil 16x Chase'; Curve='Trefoil'; Phase='641.088'; Extra='--focus --chase --capture-zoom 16'},
    @{Name='Lissajous 16x Chase'; Curve='Lissajous'; Phase='649.055'; Extra='--focus --chase --capture-zoom 16'},
    @{Name='Orbit 16x Chase'; Curve='Orbit'; Phase='137.501'; Extra='--focus --chase --capture-zoom 16'},
    @{Name='Rose 16x Chase'; Curve='Rose'; Phase='288.232'; Extra='--focus --chase --capture-zoom 16'},
    @{Name='Star knot 16x Chase'; Curve='Star knot'; Phase='624.86'; Extra='--focus --chase --capture-zoom 16'},
    @{Name='Wave 16x Chase'; Curve='Wave'; Phase='570.0'; Extra='--focus --chase --capture-zoom 16'},
    @{Name='Christmas tree 16x Chase'; Curve='Christmas tree'; Phase='348.421'; Extra='--focus --chase --capture-zoom 16'},
    @{Name='Sin-Cos Map 16x Chase'; Curve='Sin-Cos Map'; Phase='220.0'; Extra='--focus --chase --capture-zoom 16'},
    @{Name='Trefoil normal'; Curve='Trefoil'; Phase='220'; Extra='--focus'},
    @{Name='Wave 16x Center'; Curve='Wave'; Phase='220'; Extra='--focus --follow --capture-zoom 16'},
    @{Name='Wave 3x Chase'; Curve='Wave'; Phase='220'; Extra='--focus --chase --capture-zoom 3'},
    @{Name='Settings'; Curve='Trefoil'; Phase='220'; Extra='--capture-settings'}
)
if ($FullHd) {
    $workloads += @(
        @{Name='Trefoil 1920x1080 normal UI'; Curve='Trefoil'; Phase='220'; Extra='--garland'; Size='1920x1080'},
        @{Name='Trefoil 1920x1080 16x Chase UI'; Curve='Trefoil'; Phase='641.088'; Extra='--garland --chase --capture-zoom 16'; Size='1920x1080'}
    )
}
function Invoke-Capture([string]$Exe,[hashtable]$Workload,[string]$Variant) {
    $dir = Join-Path ([System.IO.Path]::GetTempPath()) ('MathSaver-paired-' + [Guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($dir)
    $proc = $null
    try {
        $profile = Join-Path $dir 'curves.json'
        [IO.File]::WriteAllText($profile, '{"palette":"Teal","point_effect":"Comet"}', [Text.UTF8Encoding]::new($false))
        $capture = Join-Path $dir 'frame.ppm'
        $start = [Diagnostics.ProcessStartInfo]::new()
        $start.FileName = $Exe
        $size = if ($Workload.ContainsKey('Size')) { $Workload.Size } else { '640x360' }
        $start.Arguments = ('--profile "{0}" --curve "{1}" --capture-phase {5} --capture-size {6} --capture-frames {2} --capture "{3}" {4}' -f $dir,$Workload.Curve,$Frames,$capture,$Workload.Extra,$Workload.Phase,$size)
        $start.UseShellExecute = $false
        $start.RedirectStandardError = $true
        $start.RedirectStandardOutput = $true
        $proc = [Diagnostics.Process]::Start($start)
        $stdout = $proc.StandardOutput.ReadToEndAsync()
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $times = [Collections.Generic.List[double]]::new()
        $adapter = ''
        $peak = $null
        while ($true) {
            $read = $proc.StandardError.ReadLineAsync()
            if (-not $read.Wait(120000)) { throw 'Capture stalled for 120 seconds.' }
            $line = $read.Result
            if ($null -eq $line) { break }
            if ($line.StartsWith('Offscreen adapter:')) { $adapter = $line }
            if ($line.StartsWith('Captured ')) {
                $times.Add($clock.Elapsed.TotalMilliseconds)
                try { $proc.Refresh(); $v = $proc.PeakWorkingSet64; if ($null -eq $peak -or $v -gt $peak) { $peak = $v } } catch {}
            }
        }
        if (-not $proc.WaitForExit(120000)) { throw 'Capture did not exit.' }
        if ($proc.ExitCode -ne 0 -or $times.Count -ne $Frames) { throw "Capture failed or returned incomplete frames ($($times.Count)/$Frames)." }
        $cpu = $null
        try { $cpu = $proc.TotalProcessorTime.TotalSeconds } catch {}
        $intervals = @(for ($i=5; $i -lt $times.Count; $i++) { $times[$i]-$times[$i-1] })
        $sorted = @($intervals | Sort-Object)
        $n = $sorted.Count
        $p50 = if ($n % 2 -eq 1) { $sorted[[int][Math]::Floor($n/2)] } else { ($sorted[$n/2-1]+$sorted[$n/2])/2 }
        [PSCustomObject]@{workload=$Workload.Name; variant=$Variant; size=$size; frames=$times.Count; intervals=$n; p50_ms=$p50; p95_ms=$sorted[[int][Math]::Floor(($n-1)*0.95)]; cpu_seconds=$cpu; peak_working_set_bytes=$peak; adapter=$adapter}
    } finally {
        if ($null -ne $proc) { if (-not $proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }; $proc.Dispose() }
        Remove-Item -LiteralPath $dir -Recurse -Force
    }
}
$runs = @(foreach ($workload in $workloads) {
    foreach ($pair in @(@{Exe=$basePath;Variant='baseline'},@{Exe=$candidatePath;Variant='candidate'},@{Exe=$candidatePath;Variant='candidate'},@{Exe=$basePath;Variant='baseline'})) {
        Invoke-Capture $pair.Exe $workload $pair.Variant
    }
})
$result = [PSCustomObject]@{
    baseline_sha256=(Get-FileHash -LiteralPath $basePath -Algorithm SHA256).Hash
    candidate_sha256=(Get-FileHash -LiteralPath $candidatePath -Algorithm SHA256).Hash
    methodology='ABBA per workload; native offscreen capture at recorded size (optional FullHd includes normal and Chase max with UI); fixed per-workload phase and simulation 60Hz; discard first four intervals; CPU seconds total process, peak working set sampled; host-side readback intervals include readback/I/O, not display FPS or measured GPU utilization.'
    runs=$runs
}
$result | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 -LiteralPath $Output
Write-Host "Saved $Output"
