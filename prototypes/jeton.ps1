# Demande un jeton au serveur, puis lance un prototype avec ce jeton dans son environnement.
# usage : powershell -ExecutionPolicy Bypass -File jeton.ps1 https://DOMAINE_API .\programme.exe [options]
# Le code d'accès se tape au clavier : ni lui ni le jeton n'apparaissent dans une commande.
# $env:ONDCORD_SALON : numéro du salon, 1 par défaut. Le mot ADRESSE devient l'adresse du salon.
$ErrorActionPreference = "Stop"
if ($args.Count -lt 2) { Write-Host "usage : jeton.ps1 https://DOMAINE_API .\programme.exe [options]"; exit 2 }
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$salon = if ($env:ONDCORD_SALON) { $env:ONDCORD_SALON } else { "1" }
$code = [Net.NetworkCredential]::new("", (Read-Host "Code d'accès" -AsSecureString)).Password
$acces = Invoke-RestMethod -Method Post -TimeoutSec 15 -Uri "$($args[0].TrimEnd('/'))/api/v1/salons/$salon/vocal" -Headers @{ Authorization = "Bearer $code" }
$env:LIVEKIT_URL = $acces.url
# Chaque prototype a son nom de variable.
$env:LIVEKIT_JETON = $env:LIVEKIT_TOKEN = $env:ONDCORD_JETON = $acces.jeton
$programme = $args[1]
$options = @($args | Select-Object -Skip 2 | ForEach-Object { if ($_ -ceq "ADRESSE") { $acces.url } else { $_ } })
try { & $programme @options } finally {
    Remove-Item Env:LIVEKIT_JETON, Env:LIVEKIT_TOKEN, Env:ONDCORD_JETON -ErrorAction SilentlyContinue
}
exit $LASTEXITCODE
