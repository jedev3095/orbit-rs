$d = "C:\Users\user\AppData\Local\Temp\orbit-ui-test"
Get-Process orbit -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "*orbit-rs*" } | Stop-Process -Force
Start-Sleep 1
Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match 'orbit-ui-test' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep 2
Remove-Item -Recurse -Force $d -ErrorAction SilentlyContinue; New-Item -ItemType Directory $d | Out-Null
$env:Path += ";$env:USERPROFILE\.cargo\bin"; $env:ORBIT_SEED_DIR = $d
Push-Location C:\Users\user\projects\orbit-rs
$out = cargo test seed_scratch_vault -- --ignored --nocapture 2>&1 | Select-String "ids:"
Pop-Location
$ids = ($out.Line -replace ".*ids: ", "").Trim()
Remove-Item Env:ORBIT_SEED_DIR
$env:ORBIT_DATA_DIR = $d; $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9333"
$p = Start-Process C:\Users\user\projects\orbit-rs\target\release\orbit.exe -PassThru
Start-Sleep 5
$ids
