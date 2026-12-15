param([string]$Action, [string]$Match = "")
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class W {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(P p, IntPtr l);
  [DllImport("user32.dll")] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static List<KeyValuePair<IntPtr,string>> All(uint pid) {
    var r = new List<KeyValuePair<IntPtr,string>>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { var s = new StringBuilder(256); GetWindowText(h, s, 256); if (s.Length > 0) r.Add(new KeyValuePair<IntPtr,string>(h, s.ToString())); } return true; }, IntPtr.Zero);
    return r;
  }
}
"@
$pid1 = (Get-Process orbit | Where-Object { $_.Path -like "*orbit-rs*" } | Select-Object -First 1).Id
$wins = [W]::All([uint32]$pid1)
if ($Action -eq "list") { $wins | ForEach-Object { $_.Value } }
if ($Action -eq "close") { foreach ($w in $wins) { if ($w.Value -like "*$Match*") { [void][W]::PostMessage($w.Key, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) } } }
