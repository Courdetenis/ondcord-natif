# La surcouche par-dessus un faux jeu, sur un vrai bureau : ce que le jeu reçoit, et ce qu'elle coûte.
# Attend que personne ne touche au PC, puis prend le second écran. N'ouvre aucun vrai jeu.
#   .\outils\surcouche.ps1 -Banc <essais de interface.exe> -Jeu <faux_jeu.exe> -Quoi gestes|cout|seul|heure
param([string]$Banc,[string]$Jeu,[string]$Quoi='gestes',[int]$Inactif=30,[int]$Patience=600,[int]$Ecran=1,
      [string]$Zone='2560,174,1920,1080',[int]$Minutes=60,[int]$Tours=3)
$ErrorActionPreference='Stop'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Repos {
  struct L { public uint s, t; }
  [DllImport("user32")] static extern bool GetLastInputInfo(ref L l);
  public static uint Secondes() { var l = new L(); l.s = 8; GetLastInputInfo(ref l);
    return unchecked((uint)Environment.TickCount - l.t) / 1000; }
}
'@
$dossier=Join-Path ([IO.Path]::GetTempPath()) "ondcord-surcouche-$PID"
New-Item -ItemType Directory -Force $dossier | Out-Null
# Un nom de jeu connu : la détection le reconnaît sans aucun réglage.
$faux=Join-Path $dossier 'overwatch.exe'; Copy-Item $Jeu $faux

function Wait-Repos {
  $fin=(Get-Date).AddSeconds($Patience)
  while([Repos]::Secondes() -lt $Inactif){ if((Get-Date) -gt $fin){ 'PC occupé : rien essayé'; exit 3 }; Start-Sleep 2 }
}
function Start-Banc($reglages){
  foreach($n in 'DUREE','COUPEE','PRESENTS','PARLENT','PLACE','TAILLE','ALLEES','RACCROCHE','ECRAN','SALON'){
    [Environment]::SetEnvironmentVariable("BANC_$n",$reglages[$n]) }
  Start-Process $Banc '--ignored --exact surcouche::banc::banc --nocapture' -PassThru -WindowStyle Hidden `
    -RedirectStandardOutput "$dossier\banc.txt" -RedirectStandardError "$dossier\erreurs.txt"
}
function Start-Jeu($mots){
  Start-Process $faux $mots -PassThru -RedirectStandardOutput "$dossier\jeu.txt" -WindowStyle Hidden }
# Temps de calcul et de carte graphique cumulés, mémoire privée.
function Get-Releve($p){
  $p.Refresh()
  $gpu=Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine -Filter "Name like 'pid[_]$($p.Id)[_]%'"
  [pscustomobject]@{ Quand=Get-Date; Cpu=$p.TotalProcessorTime.TotalSeconds; Memoire=$p.PrivateMemorySize64/1MB
    Gpu=($gpu | Measure-Object UtilizationPercentage -Sum).Sum/1e7; Poignees=$p.HandleCount } }
function Get-Cout($a,$b){
  $s=($b.Quand-$a.Quand).TotalSeconds
  'processeur {0:N2} % du PC, carte graphique {1:N2} %, mémoire {2:N0} Mo, poignées {3}' -f `
    (100*($b.Cpu-$a.Cpu)/$s/[Environment]::ProcessorCount),(100*($b.Gpu-$a.Gpu)/$s),$b.Memoire,$b.Poignees }

# Le premier relevé de la carte graphique prend plusieurs secondes.
$null=Get-Releve (Get-Process -Id $PID)
try { switch($Quoi){
  'gestes' {
    Wait-Repos
    foreach($place in 0,5){
      "== place $place"
      $b=Start-Banc @{DUREE='22';PRESENTS='10';PLACE="$place"}; Start-Sleep 3
      $j=Start-Jeu "--plein --ecran $Ecran --robot"; $j.WaitForExit(); $b.WaitForExit()
      Get-Content "$dossier\banc.txt" | Select-String 'posée|présents|test '; Get-Content "$dossier\jeu.txt" } }
  'cout' {
    Wait-Repos
    foreach($tour in 1..$Tours){ foreach($cas in 'sans','avec'){
      $r=@{DUREE='24';SALON='4';PRESENTS='6'}; if($cas -eq 'sans'){$r.COUPEE='1'}
      $b=Start-Banc $r; Start-Sleep 8; $j=Start-Jeu "--plein --ecran $Ecran --duree 13"
      Start-Sleep 4; $a=Get-Releve $b; Start-Sleep 8; $z=Get-Releve $b; $j.WaitForExit()
      "$cas : $(Get-Cout $a $z) ; jeu : $((Get-Content "$dossier\jeu.txt" | Select-String 'images par') -replace 'images par seconde : ')"
      $b.WaitForExit() } } }
  'seul' {
    # Ce que coûte OndCord avec et sans elle, sans jeu : un jeu imaginaire est devant.
    foreach($cas in 'sans','avec','muette'){
      $r=@{DUREE='24';SALON='5';PRESENTS='6';ECRAN=$Zone;PLACE='5'}
      if($cas -eq 'sans'){$r.COUPEE='1'}; if($cas -eq 'muette'){$r.PARLENT='0'}
      $b=Start-Banc $r; Start-Sleep 12; $a=Get-Releve $b; Start-Sleep 8; "$cas : $(Get-Cout $a (Get-Releve $b))"
      $b.WaitForExit() } }
  'heure' {
    # Ne prend la place d'aucune fenêtre : un jeu imaginaire reste devant.
    $b=Start-Banc @{DUREE="$($Minutes*60+30)";PRESENTS='6';ALLEES='5';ECRAN=$Zone;PLACE='5'}
    Start-Sleep 15; $avant=Get-Releve $b
    foreach($n in 1..[Math]::Ceiling($Minutes/5)){
      Start-Sleep ([Math]::Min(300,$Minutes*60)); $a=Get-Releve $b; "$($n*5) min : $(Get-Cout $avant $a)"; $avant=$a }
    $b.WaitForExit() }
} } finally {
  foreach($p in $b,$j){ if($p -and -not $p.HasExited){ $p.Kill(); $p.WaitForExit() } }
  Remove-Item -Recurse -Force $dossier }
