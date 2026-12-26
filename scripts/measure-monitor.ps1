param(
    [Parameter(Mandatory=$true)]
    [ValidateSet('Before','After')]
    [string]$Label,
    [ValidateRange(10,3600)]
    [int]$Seconds = 60
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\release\system-monitor.exe'
if (!(Test-Path -LiteralPath $exe)) { throw 'Build the release executable first.' }
if (Get-Process -Name 'system-monitor' -ErrorAction SilentlyContinue) {
    throw 'Close the existing System Monitor window before starting this run.'
}
$cores = [Environment]::ProcessorCount
$size = [math]::Round((Get-Item -LiteralPath $exe).Length / 1MB, 3)
$folder = Join-Path $root 'target\benchmarks'
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$stem = Join-Path $folder "$Label-$stamp"
$app = Start-Process -FilePath $exe -WorkingDirectory $root -PassThru
Write-Host "Open Processes and select system-monitor.exe PID $($app.Id). Leave updates running."
Read-Host 'Press Enter when both graphs are visible' | Out-Null
Write-Host "Warming up for 10 seconds. Leave the details page visible for another $Seconds seconds."
Start-Sleep -Seconds 10
$app.Refresh()
if ($app.HasExited) { throw 'Monitor closed before sampling.' }
$initial = $app.TotalProcessorTime.TotalSeconds
$clock = [Diagnostics.Stopwatch]::StartNew()
$rows = @(
    for ($i = 1; $i -le $Seconds; $i++) {
        Start-Sleep -Seconds 1
        $app.Refresh()
        if ($app.HasExited) { throw 'Monitor closed during sampling. Repeat this run.' }
        $cpu = $app.TotalProcessorTime.TotalSeconds
        $elapsed = $clock.Elapsed.TotalSeconds
        [pscustomobject]@{
            Seconds = [math]::Round($elapsed, 3)
            CpuSeconds = $cpu - $initial
            WorkingSetMiB = [math]::Round($app.WorkingSet64 / 1MB, 3)
            PrivateCommitMiB = [math]::Round($app.PrivateMemorySize64 / 1MB, 3)
            Handles = $app.HandleCount
        }
    }
)
$clock.Stop()
$ws = $rows | Measure-Object -Property WorkingSetMiB -Average -Maximum
$privateStats = $rows | Measure-Object -Property PrivateCommitMiB -Average
$summary = [pscustomobject]@{
    Build = $Label
    Samples = $rows.Count
    ElapsedSeconds = [math]::Round($elapsed, 2)
    LogicalProcessors = $cores
    ExeMiB = $size
    AvgCpuPercent = [math]::Round(100 * ($cpu - $initial) / ($elapsed * $cores), 3)
    AvgWorkingSetMiB = [math]::Round($ws.Average, 2)
    PeakWorkingSetMiB = $ws.Maximum
    AvgPrivateCommitMiB = [math]::Round($privateStats.Average, 2)
    HandleChange = $rows[-1].Handles - $rows[0].Handles
}
$rows | Export-Csv -LiteralPath "$stem-samples.csv" -NoTypeInformation
$summary | Export-Csv -LiteralPath "$stem-summary.csv" -NoTypeInformation
$summary | Format-List
Write-Host "Reports saved in $folder. Close System Monitor normally before rebuilding."
