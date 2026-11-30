Add-Type -TypeDefinition 'using System;using System.Runtime.InteropServices; public class W{ [DllImport("user32.dll")] public static extern bool GetWindowDisplayAffinity(IntPtr h, out uint a); [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i); }'
$procs = Get-Process shadow -ErrorAction SilentlyContinue
if (-not $procs) { Write-Error 'shadow.exe non in esecuzione'; exit 1 }
$fail = $false
foreach ($p in $procs) {
    $a = 0
    [void][W]::GetWindowDisplayAffinity($p.MainWindowHandle, [ref]$a)
    # WS_EX_LAYERED: senza, UpdateLayeredWindow non puo' mostrare nulla.
    $layered = ([W]::GetWindowLong($p.MainWindowHandle, -20) -band 0x80000) -ne 0
    $state = if ($a -eq 0x11) { 'OK  esclusa dalla cattura' } else { $fail = $true; 'FAIL non esclusa' }
    if (-not $layered) { $fail = $true; $state += ' / FAIL non layered' }
    '{0,-28} pid={1} affinity=0x{2:X} layered={3}' -f $state, $p.Id, $a, $layered
}
if ($fail) { exit 1 }
