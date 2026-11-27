# Instala o argb-status: copia para %USERPROFILE%\.argb-status\app, troca o plugin do SignalRGB
# e registra o plugin no Claude Code. Desfazer: uninstall.ps1
$ErrorActionPreference = 'Stop'

$data    = Join-Path $env:USERPROFILE '.argb-status'
$app     = Join-Path $data 'app'
$backup  = Join-Path $data 'backup'
$plugins = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'WhirlwindFX\Plugins'
$old     = 'Colorful_Motherboard_Controller.js'
$ours    = 'ARGB_Status_Colorful.js'
$launcher = Join-Path $env:LOCALAPPDATA 'VortxEngine\SignalRgbLauncher.exe'

foreach ($tool in 'node', 'claude') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "'$tool' nao encontrado no PATH." }
}
if (-not (Test-Path $launcher)) { throw 'SignalRGB nao encontrado.' }

# Copia a aplicacao para um lugar permanente.
New-Item -ItemType Directory -Force $app, $backup, $plugins | Out-Null
if ((Resolve-Path $PSScriptRoot).Path -ne (Resolve-Path $app).Path) {
    foreach ($item in 'plugin', '.claude-plugin', 'signalrgb', 'tools', 'test', 'package.json', 'README.md', 'install.ps1', 'uninstall.ps1') {
        $target = Join-Path $app $item
        if (Test-Path $target) { Remove-Item $target -Recurse -Force }
        Copy-Item (Join-Path $PSScriptRoot $item) $target -Recurse -Force
    }
}

# Guarda o plugin anterior do SignalRGB (nunca sobrescreve uma copia ja guardada).
$saved = Join-Path $backup $old
foreach ($candidate in (Join-Path $plugins $old), (Join-Path $PSScriptRoot "backup\$old")) {
    if ((Test-Path $candidate) -and -not (Test-Path $saved)) { Copy-Item $candidate $saved }
}

$previous = Join-Path $plugins $old
if ((Test-Path $previous) -and -not (Test-Path $saved)) { throw "Sem copia de seguranca de $old; nada foi removido." }
$source = Join-Path $app "signalrgb\$ours"
$target = Join-Path $plugins $ours
# O SignalRGB so e reiniciado quando o plugin dele muda.
if ((Test-Path $previous) -or -not (Test-Path $target) -or (Get-FileHash $source).Hash -ne (Get-FileHash $target).Hash) {
    Stop-Process -Name SignalRgb, SignalRgbLauncher -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    try {
        if (Test-Path $previous) { Remove-Item $previous -Force }
        Copy-Item $source $target -Force
    }
    finally {
        # Mesmo se a copia falhar, o SignalRGB volta a rodar.
        Start-Process $launcher -ArgumentList '--silent'
    }
}

# Registra no Claude Code.
if ((claude plugin marketplace list | Out-String) -match 'argb-local') { claude plugin marketplace remove argb-local | Out-Null }
claude plugin marketplace add $app
if ($LASTEXITCODE -ne 0) { throw 'Falha ao registrar o marketplace local.' }
claude plugin install argb-status@argb-local
if ($LASTEXITCODE -ne 0) { throw 'Falha ao instalar o plugin no Claude Code.' }

# So agora encerra o servico antigo: o proximo hook ja inicia o codigo novo.
try { Invoke-RestMethod -Method Post -Uri 'http://127.0.0.1:17918/shutdown' -ContentType 'application/json' -Body '{}' -TimeoutSec 2 | Out-Null } catch {}

'Instalado. Abra uma nova sessao do Claude Code. Configuracao: http://127.0.0.1:17918/'
