# arrow to the knee
param([int]$Runs = 3, [int[]]$Counts = @(18,1000))
$ErrorActionPreference = 'Stop'
$experimentRoot = $PSScriptRoot
$verificationRoot = Join-Path $experimentRoot 'verification'
New-Item -ItemType Directory -Path $verificationRoot -Force | Out-Null

function Get-TreeSample([int]$rootProcessId, [hashtable]$known) {
    $inventory = @(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name)
    $members = [Collections.Generic.HashSet[int]]::new()
    [void]$members.Add($rootProcessId)
    do {
        $added = $false
        foreach ($entry in $inventory) {
            if ($members.Contains([int]$entry.ParentProcessId) -and $members.Add([int]$entry.ProcessId)) { $added = $true }
        }
    } while ($added)
    $privateBytes = 0.0; $workingSet = 0.0; $cpuSeconds = 0.0; $processCount = 0
    foreach ($member in $members) {
        try {
            $process = Get-Process -Id $member -ErrorAction Stop
            $known[$member] = @{ Started = $process.StartTime; Name = $process.ProcessName }
            $privateBytes += $process.PrivateMemorySize64
            $workingSet += $process.WorkingSet64
            $cpuSeconds += $process.TotalProcessorTime.TotalSeconds
            $processCount++
        } catch {}
    }
    [pscustomobject]@{ PrivateBytes = $privateBytes; WorkingSet = $workingSet; CpuSeconds = $cpuSeconds; ProcessCount = $processCount; At = [DateTime]::UtcNow }
}

function Close-Experiment($rootProcess, [DateTime]$started, [string]$expectedPath, [hashtable]$known) {
    if (!$rootProcess.HasExited) {
        $rootProcess.Refresh()
        if ($rootProcess.StartTime -ne $started -or $rootProcess.Path -ne $expectedPath) { throw 'Experiment process identity changed; refusing to stop it.' }
        [void]$rootProcess.CloseMainWindow()
        if (!$rootProcess.WaitForExit(5000)) { $rootProcess.Kill($true); $rootProcess.WaitForExit() }
    }
    foreach ($member in @($known.Keys)) {
        try {
            $process = Get-Process -Id $member -ErrorAction Stop
            if ($process.StartTime -eq $known[$member].Started -and $process.ProcessName -eq $known[$member].Name) { $process.Kill(); $process.WaitForExit(2000) | Out-Null }
        } catch {}
    }
}

function Median($values) {
    $sorted = @($values | Sort-Object)
    if ($sorted.Count % 2) { return $sorted[[int][Math]::Floor($sorted.Count / 2)] }
    return ($sorted[$sorted.Count / 2 - 1] + $sorted[$sorted.Count / 2]) / 2
}

$trials = [Collections.Generic.List[object]]::new()
foreach ($count in $Counts) {
    foreach ($run in 1..$Runs) {
        foreach ($renderer in @('slint','webview')) {
            $binaryName = if ($renderer -eq 'slint') { 'Accounts-Slint.exe' } else { 'Accounts-WebView-Baseline.exe' }
            $binaryPath = Join-Path $experimentRoot $binaryName
            if (!(Test-Path -LiteralPath $binaryPath)) { throw "Build $binaryName first." }
            $trialRoot = Join-Path $verificationRoot ("trial-$renderer-$count-$run-" + [Guid]::NewGuid().ToString('N'))
            New-Item -ItemType Directory -Path $trialRoot | Out-Null
            $readyFile = Join-Path $trialRoot 'ready'
            $arguments = @('--rows',"$count",'--ready-file',"`"$readyFile`"",'--quit-after','90')
            if ($renderer -eq 'webview') { $arguments += @('--profile',"`"$(Join-Path $trialRoot 'profile')`"") }
            $process = Start-Process -FilePath $binaryPath -ArgumentList $arguments -PassThru -WindowStyle Normal
            $started = $process.StartTime
            $known = @{}
            try {
                $deadline = [DateTime]::UtcNow.AddSeconds(30)
                while (!(Test-Path -LiteralPath $readyFile)) {
                    if ($process.HasExited) { throw "$renderer exited before rendering (exit code $($process.ExitCode))." }
                    if ([DateTime]::UtcNow -gt $deadline) { throw "$renderer did not signal a rendered window." }
                    Start-Sleep -Milliseconds 100
                }
                Start-Sleep -Seconds 5
                $first = Get-TreeSample $process.Id $known
                $samples = [Collections.Generic.List[object]]::new()
                $samples.Add($first)
                foreach ($sampleIndex in 1..4) {
                    Start-Sleep -Milliseconds 750
                    $samples.Add((Get-TreeSample $process.Id $known))
                }
                $last = $samples[$samples.Count - 1]
                $elapsed = ($last.At - $first.At).TotalSeconds
                $cpu = [Math]::Max(0,($last.CpuSeconds - $first.CpuSeconds) / $elapsed / [Environment]::ProcessorCount * 100)
                $trial = [pscustomobject]@{
                    Renderer = $renderer; Accounts = $count; Run = $run
                    PrivateMiB = [Math]::Round((Median ($samples | ForEach-Object PrivateBytes)) / 1MB,2)
                    WorkingSetMiB = [Math]::Round((Median ($samples | ForEach-Object WorkingSet)) / 1MB,2)
                    ProcessCount = Median ($samples | ForEach-Object ProcessCount)
                    IdleCpuPercent = [Math]::Round($cpu,3)
                }
                $trials.Add($trial)
                Write-Output "$renderer / $count accounts / run $run : $($trial.PrivateMiB) MiB private, $($trial.WorkingSetMiB) MiB working set, $($trial.ProcessCount) processes"
            } finally {
                Close-Experiment $process $started $binaryPath $known
                $resolvedTrial = [IO.Path]::GetFullPath($trialRoot)
                $allowedPrefix = [IO.Path]::GetFullPath($verificationRoot) + [IO.Path]::DirectorySeparatorChar
                if (!$resolvedTrial.StartsWith($allowedPrefix,[StringComparison]::OrdinalIgnoreCase)) { throw 'Refusing cleanup outside the experiment folder.' }
                if (Test-Path -LiteralPath $resolvedTrial) { Remove-Item -LiteralPath $resolvedTrial -Recurse -Force }
            }
        }
    }
}
$summary = foreach ($count in $Counts) {
    foreach ($renderer in @('slint','webview')) {
        $set = @($trials | Where-Object { $_.Renderer -eq $renderer -and $_.Accounts -eq $count })
        [pscustomobject]@{
            Renderer = $renderer; Accounts = $count; Runs = $set.Count
            MedianPrivateMiB = [Math]::Round((Median ($set | ForEach-Object PrivateMiB)),2)
            MedianWorkingSetMiB = [Math]::Round((Median ($set | ForEach-Object WorkingSetMiB)),2)
            MedianProcessCount = Median ($set | ForEach-Object ProcessCount)
            MedianIdleCpuPercent = [Math]::Round((Median ($set | ForEach-Object IdleCpuPercent)),3)
        }
    }
}
[pscustomobject]@{
    Method = 'Release builds; 1080x720 logical windows; same fictional dataset; readiness signal then 5s settle; 5 whole-process-tree samples per run; 3 runs per renderer and count by default.'
    Limits = 'UI-only comparison, not the complete Orbit app. Working-set sums can double-count shared pages. Private bytes are committed memory, not resident RAM. GPU memory is not included. Native rows are virtualised; WebView renders pages of at most 25 rows.'
    Trials = $trials.ToArray(); Summary = @($summary)
} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $verificationRoot 'memory.json') -Encoding utf8
$summary | Format-Table -AutoSize
