# Deux images côte à côte : la maquette ou la référence, puis la nôtre.
param([string]$Sortie,[string]$A,[string]$B,[string]$TA='Maquette',[string]$TB='OndCord',[int]$L=1200)
Add-Type -AssemblyName System.Drawing
$i=@($A,$B)|%{[Drawing.Image]::FromFile($_)}; $h=[int]($L*$i[0].Height/$i[0].Width)
$im=New-Object Drawing.Bitmap ($L*2+12),($h+44); $g=[Drawing.Graphics]::FromImage($im)
$g.InterpolationMode='HighQualityBicubic'; $g.Clear([Drawing.Color]::FromArgb(20,16,22))
$f=New-Object Drawing.Font 'Segoe UI',18; $x=0
foreach($k in 0,1){$g.DrawString(@($TA,$TB)[$k],$f,[Drawing.Brushes]::White,$x+10,4)
 $hh=[int]($L*$i[$k].Height/$i[$k].Width); $g.DrawImage($i[$k],$x,44,$L,$hh); $x+=$L+12}
$im.Save($Sortie); $g.Dispose(); $i|%{$_.Dispose()}
