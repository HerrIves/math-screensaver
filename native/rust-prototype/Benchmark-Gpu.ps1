# Local observer only: never starts, stops or restores an executable.
# Start only a trusted build allowed by your security software, then supply its PID.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][ValidateRange(1,2147483647)][int]$TargetPid,
    [Parameter(Mandatory=$true)][ValidateSet('baseline','candidate')][string]$Variant,
    [Parameter(Mandatory=$true)][ValidateSet('Orbit','Center','Chase')][string]$Scene,
    # The observed zoom; Center starts at the build's maximum, Chase at 3.
    [Parameter(Mandatory=$true)][ValidateRange(0.25,64)][double]$Zoom,
    [Parameter(Mandatory=$true)][ValidatePattern('^[0-9]{3,5}x[0-9]{3,5}$')][string]$Resolution,
    [string]$Curve = 'Christmas tree',
    [ValidateSet('Comet','Star','Christmas Star')][string]$PointEffect = 'Christmas Star',
    [ValidateSet('Gold','Teal','Blue','Violet','Pink','Garland')][string]$Palette = 'Garland',
    [ValidateRange(10,120)][int]$Seconds = 30,
    [string]$Output = ('MathSaver-gpu-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.json')
)
$ErrorActionPreference = 'Stop'
$process = Get-Process -Id $TargetPid
$startTime = $process.StartTime
$hash = $null
try {
    $image = $process.Path
    if ($image -match '^[A-Za-z]:\\') {
        $drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($image))
        if ($drive.DriveType -in @([IO.DriveType]::Fixed,[IO.DriveType]::Removable)) {
            $hash = (Get-FileHash -LiteralPath $image -Algorithm SHA256).Hash
        }
    }
} catch {}
$prefix = 'pid_' + $TargetPid + '_'
$logical = [Environment]::ProcessorCount
$clock = [Diagnostics.Stopwatch]::StartNew()
$lastTime = 0.0
$lastCpu = $process.TotalProcessorTime.TotalSeconds
$samples = [Collections.Generic.List[object]]::new()
$counterError = $null
while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
    Start-Sleep -Milliseconds 1000
    $process.Refresh()
    if ($process.HasExited -or $process.StartTime -ne $startTime) {
        Write-Warning 'Process exited or changed before the sample interval finished; results are partial.'
        break
    }
    $now = $clock.Elapsed.TotalSeconds
    $cpu = $process.TotalProcessorTime.TotalSeconds
    $cpuPercent = 100.0 * ($cpu - $lastCpu) / (($now - $lastTime) * $logical)
    $lastTime = $now
    $lastCpu = $cpu
    $gpu = $null
    if ($null -eq $counterError) {
        try {
            # CIM class/property names are locale-neutral. The connection is local.
            $observed = @(Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -OperationTimeoutSec 5 -Filter ("Name LIKE '" + $prefix + "%'") |
                Where-Object { $_.Name.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) })
            if ($observed.Count -gt 0) {
                $gpu = @($observed | ForEach-Object {
                    [PSCustomObject]@{engine=$_.Name.Substring($prefix.Length); utilization_percent=[double]$_.UtilizationPercentage}
                })
            }
        } catch {
            $counterError = 'Local GPU Engine CIM counter unavailable; GPU utilization not measured.'
            Write-Warning $counterError
        }
    }
    $samples.Add([PSCustomObject]@{
        elapsed_seconds=$now
        normalized_cpu_percent=$cpuPercent
        working_set_bytes=$process.WorkingSet64
        peak_working_set_bytes=$process.PeakWorkingSet64
        gpu_engines=$gpu
    })
}
function Summary([double[]]$Values) {
    if ($null -eq $Values -or $Values.Count -eq 0) { return $null }
    $sorted = @($Values | Sort-Object)
    [PSCustomObject]@{
        count=$sorted.Count
        mean=($sorted | Measure-Object -Average).Average
        p50=$sorted[[int][Math]::Ceiling(($sorted.Count-1)*0.5)]
        p95=$sorted[[int][Math]::Ceiling(($sorted.Count-1)*0.95)]
        max=$sorted[-1]
    }
}
$engineSamples = @($samples | ForEach-Object { $_.gpu_engines } | Where-Object { $null -ne $_ })
$engineSummary = @(foreach ($group in ($engineSamples | Group-Object engine)) {
    [PSCustomObject]@{engine=$group.Name; values=(Summary @($group.Group | ForEach-Object { $_.utilization_percent }))}
})
$maxSamples = @(foreach ($sample in $samples) {
    if ($null -ne $sample.gpu_engines -and $sample.gpu_engines.Count -gt 0) {
        ($sample.gpu_engines | Measure-Object -Property utilization_percent -Maximum).Maximum
    }
})
$result = [PSCustomObject]@{
    variant=$Variant; sha256=$hash; scene_reported=$Scene; zoom_reported=$Zoom; resolution_reported=$Resolution
    curve_reported=$Curve; effect_reported=$PointEffect; palette_reported=$Palette
    requested_seconds=$Seconds; observed_seconds=$clock.Elapsed.TotalSeconds; logical_processors=$logical
    gpu_counter_error=$counterError
    max_observed_engine_percent=(Summary $maxSamples)
    gpu_engines=$engineSummary
    cpu_percent=(Summary @($samples | ForEach-Object { $_.normalized_cpu_percent }))
    working_set_bytes=(Summary @($samples | ForEach-Object { $_.working_set_bytes }))
    samples=$samples
    methodology='Local process-only samples; highest observed engine is not aggregate adapter utilization. Missing engine samples are unknown, not zero. CPU normalized to all logical processors. Scene, zoom and resolution labels supplied by the operator; no FPS measurement or verification of actual zoom.'
}
$result | ConvertTo-Json -Depth 7 | Set-Content -Encoding UTF8 -LiteralPath $Output
Write-Host "Saved $Output"
