# Desfaz a instalacao: remove o plugin do Claude Code e devolve o plugin anterior do SignalRGB.
# Mantem %USERPROFILE%\.argb-status (configuracao e copias de seguranca).
$ErrorActionPreference = 'Stop'

$data    = Join-Path $env:USERPROFILE '.argb-status'
$saved   = Join-Path $data 'backup\Colorful_Motherboard_Controller.js'
$plugins = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'WhirlwindFX\Plugins'
$launcher = Join-Path $env:LOCALAPPDATA 'VortxEngine\SignalRgbLauncher.exe'

claude plugin uninstall argb-status@argb-local
claude plugin marketplace remove argb-local

try { Invoke-RestMethod -Method Post -Uri 'http://127.0.0.1:17918/shutdown' -ContentType 'application/json' -Body '{}' -TimeoutSec 2 | Out-Null } catch {}

Stop-Process -Name SignalRgb, SignalRgbLauncher -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
# So existe copia quando a instalacao substituiu um plugin anterior.
$restore = Test-Path $saved
if ($restore) { Copy-Item $saved (Join-Path $plugins 'Colorful_Motherboard_Controller.js') -Force }
$ours = Join-Path $plugins 'ARGB_Status_Colorful.js'
if (Test-Path $ours) { Remove-Item $ours -Force }
Start-Process $launcher -ArgumentList '--silent'

if ($restore) { 'Removido. O SignalRGB voltou ao plugin anterior.' }
else { 'Removido. Nao havia plugin anterior guardado.' }
