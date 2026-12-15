param([string]$Path, [string]$TitleLike)
Add-Type -AssemblyName System.Windows.Forms, Microsoft.VisualBasic
$p = Get-Process orbit | Where-Object { $_.Path -like "*orbit-rs*" } | Select-Object -First 1
$end = (Get-Date).AddSeconds(10)
while ((Get-Date) -lt $end) {
  $w = Get-Process | Where-Object { $_.MainWindowTitle -like "*$TitleLike*" } | Select-Object -First 1
  if ($w) { [Microsoft.VisualBasic.Interaction]::AppActivate($w.Id); Start-Sleep -Milliseconds 700; [System.Windows.Forms.SendKeys]::SendWait($Path.Replace("{","{{}").Replace("}","{}}") + "{ENTER}"); "typed into: $($w.MainWindowTitle)"; exit 0 }
  # dialog is an owned window of orbit: look through all top-level windows of the process
  $t = (& "$PSScriptRoot\winctl.ps1" list) | Where-Object { $_ -like "*$TitleLike*" }
  if ($t) { Start-Sleep -Milliseconds 800; [void][Microsoft.VisualBasic.Interaction]::AppActivate($p.Id); [System.Windows.Forms.SendKeys]::SendWait($Path + "{ENTER}"); "typed (via list): $t"; exit 0 }
  Start-Sleep -Milliseconds 300
}
"dialog not found"; exit 1
