# Image de la seule fenêtre de l'application, jamais l'écran.
param([string]$Exe,[string]$Sortie,[int]$Attente=8,[string]$Args2='--apercu-salon',[int]$Mesure=0,[int]$Fin=0)
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;using System.Runtime.InteropServices;
public class W{[DllImport("user32.dll")]public static extern bool PrintWindow(IntPtr h,IntPtr d,uint f);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);
[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();
public struct R{public int l,t,r,b;}}
'@
[void][W]::SetProcessDPIAware()
$p=Start-Process $Exe $Args2 -PassThru -RedirectStandardOutput "$Sortie.txt"; Start-Sleep $Attente; $p.Refresh(); $h=$p.MainWindowHandle
if($Mesure){$c0=$p.TotalProcessorTime.TotalSeconds;$t0=Get-Date
 $g=(Get-Counter "\GPU Engine(pid_$($p.Id)_*engtype_3D)\Utilization Percentage" -SampleInterval 1 -MaxSamples $Mesure -EA SilentlyContinue).CounterSamples|group Timestamp|%{($_.Group|measure CookedValue -Sum).Sum}
 $p.Refresh();$d=((Get-Date)-$t0).TotalSeconds
 "cpu {0:n2} % de la machine, {1:n1} % d'un coeur; gpu {2:n1} %; mem {3:n0} Mo" -f (100*($p.TotalProcessorTime.TotalSeconds-$c0)/$d/[Environment]::ProcessorCount),(100*($p.TotalProcessorTime.TotalSeconds-$c0)/$d),($g|measure -Average).Average,($p.PrivateMemorySize64/1MB)}
$r=New-Object W+R;[void][W]::GetWindowRect($h,[ref]$r);"fenetre $($r.r-$r.l)x$($r.b-$r.t)"
$b=New-Object Drawing.Bitmap ($r.r-$r.l),($r.b-$r.t);$g=[Drawing.Graphics]::FromImage($b);$dc=$g.GetHdc()
[void][W]::PrintWindow($h,$dc,2);$g.ReleaseHdc($dc);$b.Save($Sortie);$g.Dispose()
if(!$p.WaitForExit(1000*$Fin)){Stop-Process -Id $p.Id}; gc "$Sortie.txt" -Encoding utf8
