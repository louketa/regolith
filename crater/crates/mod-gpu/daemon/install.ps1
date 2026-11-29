# Instala o nvlock-daemon.ps1 desta pasta em C:\ProgramData e reinicia o daemon.
# Rodar num PowerShell COMO ADMINISTRADOR. Faz backup antes e desfaz sozinho se o daemon
# nao voltar a publicar heartbeat. Nao toca em nvlock.conf, nvlock.ps1, tarefas de trava nem TDR.
#
#   powershell -ExecutionPolicy Bypass -File install.ps1
param(
  [string]$Dest  = 'C:\ProgramData\nvlock-daemon.ps1',
  [string]$State = 'C:\ProgramData\modo\state.json',
  [string]$Task  = 'NVIDIA-ModoGPU-Tray'
)
$ErrorActionPreference = 'Stop'

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw 'Rode como Administrador.' }

$src = Join-Path $PSScriptRoot 'nvlock-daemon.ps1'
if (-not (Test-Path $src)) { throw "nao achei $src" }

# 1. o arquivo novo precisa ser PowerShell valido
$errs = $null
[void][System.Management.Automation.Language.Parser]::ParseFile($src, [ref]$null, [ref]$errs)
if ($errs.Count) { throw "nvlock-daemon.ps1 novo tem erro de sintaxe: $($errs[0].Message)" }

# 2. backup (nunca sobrescreve backup antigo)
$bak = "$Dest.bak-" + (Get-Date -f 'yyyyMMdd-HHmmss')
Copy-Item $Dest $bak
Write-Host "backup: $bak"

function Wait-Heartbeat([int]$seg) {
  $t0 = [int64]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds())
  for ($i = 0; $i -lt $seg; $i++) {
    Start-Sleep -Seconds 1
    try {
      $s = Get-Content $State -Raw | ConvertFrom-Json
      if ($s.heartbeat -ge $t0 -and $s.mode -eq 'active') { return $s }
    } catch { }
  }
  return $null
}

function Restart-Daemon {
  Stop-ScheduledTask -TaskName $Task -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 2
  # processo orfao do daemon (se o Stop nao pegou)
  Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" |
    Where-Object { $_.CommandLine -match 'nvlock-daemon\.ps1' } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 1
  Start-ScheduledTask -TaskName $Task
}

# 3. instala e reinicia. A trava de clocks continua valendo no driver e o nvlock.ps1
#    (tarefa a cada minuto) segue reaplicando: so o daemon fica fora do ar por alguns segundos.
Copy-Item $src $Dest -Force
Restart-Daemon
$s = Wait-Heartbeat 40

if ($s -and $null -ne $s.gpu_max) {
  Write-Host "OK: daemon novo no ar (pid $($s.pid), gpu_max=$($s.gpu_max), protegido=$($s.protected))."
  exit 0
}

Write-Host 'daemon novo NAO respondeu - restaurando o backup...'
Copy-Item $bak $Dest -Force
Restart-Daemon
$s = Wait-Heartbeat 40
if ($s) { Write-Host 'backup restaurado, daemon antigo no ar. Nada foi alterado.' } else { Write-Host "ATENCAO: daemon fora do ar. Backup em $bak. Rode: Start-ScheduledTask $Task" }
exit 1
