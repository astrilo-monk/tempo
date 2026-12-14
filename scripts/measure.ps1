# Measures Tempo's CPU and memory use while it runs.
#   powershell -ExecutionPolicy Bypass -File scripts\measure.ps1 -Seconds 120
# Start Tempo and some music first, then leave the window as you want to test it.
param([int]$Seconds = 60)

$tempo = Get-Process -Name tempo -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $tempo) { Write-Host "Tempo isn't running."; exit 1 }

$cores = [Environment]::ProcessorCount
$startCpu = $tempo.TotalProcessorTime.TotalSeconds
$startMem = $tempo.WorkingSet64 / 1MB
$peak = $startMem
$clock = [Diagnostics.Stopwatch]::StartNew()
Write-Host "Measuring for $Seconds seconds..."
while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
    Start-Sleep -Seconds 1
    $tempo.Refresh()
    if ($tempo.HasExited) { Write-Host "Tempo was closed."; exit 1 }
    $peak = [Math]::Max($peak, $tempo.WorkingSet64 / 1MB)
}
$cpu = ($tempo.TotalProcessorTime.TotalSeconds - $startCpu) / $clock.Elapsed.TotalSeconds * 100

"CPU:    {0:N1}% of one core ({1:N1}% of this PC)" -f $cpu, ($cpu / $cores)
"Memory: {0:N1} MB at start, {1:N1} MB at end, {2:N1} MB peak" -f $startMem, ($tempo.WorkingSet64 / 1MB), $peak
