# Mesure le salon à 1, 5 et 10 personnes, puis 10 dans les quatre autres pièces. Une minute environ.
#   ./outils/compiler.sh build --release -p salon --example salon
#   powershell -File outils/mesurer-salon.ps1 -Exe <cible>/release/examples/salon.exe [-Avant ancien.exe]
# Ne touche ni souris ni clavier pendant la mesure : sans le focus, la scène passe à 30 images/s.
param([Parameter(Mandatory)][string]$Exe,[string]$Avant='',[int]$Secondes=4,[string]$Taille='1440x900')
Add-Type 'using System;using System.Runtime.InteropServices;public class Devant{[DllImport("user32.dll")]public static extern IntPtr GetForegroundWindow();
[DllImport("kernel32.dll")]public static extern bool GetSystemTimes(out long repos,out long noyau,out long util);}'
$coeurs=[Environment]::ProcessorCount; $plein=2100
function Mediane($v){$v=@($v|Where-Object{$null -ne $_}|Sort-Object);if($v.Count){$v[[int][math]::Floor($v.Count/2)]}else{[double]::NaN}}
# Repos et total de tous les cœurs : les compteurs du processeur changent de nom avec la langue de Windows.
function Temps{$r=$n=$u=[long]0;[void][Devant]::GetSystemTimes([ref]$r,[ref]$n,[ref]$u);$r,($n+$u)}
function Autres{@(Get-Process -Name 'OndCord*' -EA SilentlyContinue)}
function Mesurer($exe,$piece,$n){
 $sortie=[IO.Path]::GetTempFileName()
 $p=Start-Process $exe "--anime --nuit --mesure 60 --taille $Taille --decor $piece --personnes $n --parle 0,1" -PassThru -RedirectStandardOutput $sortie
 try{
  Start-Sleep 5; $p.Refresh(); $m=@()
  for($i=0;$i -lt $Secondes -and !$p.HasExited;$i++){
   $devant=[Devant]::GetForegroundWindow() -eq $p.MainWindowHandle
   $c0=$p.TotalProcessorTime.TotalMilliseconds; $o0=(Autres|Measure-Object CPU -Sum).Sum; $q0=Temps; $t=[Diagnostics.Stopwatch]::StartNew()
   $s=(Get-Counter '\GPU Engine(*engtype_3D)\Utilization Percentage' -EA SilentlyContinue).CounterSamples
   $mhz=[double](nvidia-smi --query-gpu=clocks.gr --format=csv,noheader,nounits|Select-Object -First 1)
   $p.Refresh(); $ms=$t.Elapsed.TotalMilliseconds; $q=Temps; $gpu=$s|Where-Object{$_.InstanceName -like 'pid_*'}
   $moi=($gpu|Where-Object{$_.InstanceName -like "pid_$($p.Id)_*"}|Measure-Object CookedValue -Sum).Sum
   $m+=[pscustomobject]@{
    Devant=$devant -and [Devant]::GetForegroundWindow() -eq $p.MainWindowHandle
    Images=(Select-String -Path $sortie -Pattern '^\s+(\d+) images$'|Select-Object -Last 1|ForEach-Object{[double]$_.Matches[0].Groups[1].Value})
    Gpu=$moi; Mhz=$mhz; Plein=$moi*$mhz/$plein
    Cpu=($p.TotalProcessorTime.TotalMilliseconds-$c0)/$ms*100/$coeurs
    Machine=100*(1-($q[0]-$q0[0])/($q[1]-$q0[1]))
    GpuAutres=($gpu|Measure-Object CookedValue -Sum).Sum-$moi
    CpuOndCord=((Autres|Measure-Object CPU -Sum).Sum-$o0)*1000/$ms*100/$coeurs
    Rustc=@(Get-Process rustc -EA SilentlyContinue).Count}
  }
  if($p.HasExited){"$piece $n p : fenetre fermee pendant la mesure, NON VALABLE";return}
  $garde=@($m|Where-Object Devant); $valable=$garde.Count -ge 2; if(!$valable){$garde=$m}
  $verdict=if(!$valable){'NON VALABLE : focus perdu'}elseif((Mediane $m.Machine) -gt 25 -or (Mediane $m.Rustc) -gt 0 -or (Mediane $m.GpuAutres) -gt 15){'PERTURBE'}else{'calme'}
  '{0,-10} {1,2} p : {2,3} img/s ; GPU {3,4:n1} % a {4} MHz = {5,4:n1} % a {6} ; CPU {7:n2} % ; {8:n0} Mo | machine CPU {9:n0} %, GPU des autres {10:n0} %, rustc {11}, OndCord ouvert {12:n2} % | {13}' -f `
   $piece,$n,(Mediane $garde.Images),(Mediane $garde.Gpu),(Mediane $garde.Mhz),(Mediane $garde.Plein),$plein,(Mediane $garde.Cpu),($p.PrivateMemorySize64/1MB),(Mediane $m.Machine),(Mediane $m.GpuAutres),(Mediane $m.Rustc),(Mediane $m.CpuOndCord),$verdict
 }finally{ if(!$p.HasExited){Stop-Process -Id $p.Id -Confirm:$false;$p.WaitForExit()}; Remove-Item $sortie -Confirm:$false }
}
"OndCord deja ouvert : $(@(Autres).Count) processus (laisse tranquille)"
foreach($e in @($Avant,$Exe)|Where-Object{$_}){
 "--- $(Split-Path $e -Leaf), $Taille, nuit, deux personnes parlent"
 1,5,10|ForEach-Object{Mesurer $e 'salon' $_}
 'campement','toit','station','lagon'|ForEach-Object{Mesurer $e $_ 10}
}
