#Requires -RunAsAdministrator
# Troca SO a interface: a tarefa NVIDIA-ModoGPU-Tray passa a abrir o daemon headless em vez da GUI.
# NAO toca em nvlock.ps1, nvlock.conf, tarefas NVIDIA-LockClocks-*, PowerMizer ou chaves de TDR.
$ErrorActionPreference = 'Stop'
$task = 'NVIDIA-ModoGPU-Tray'
$src  = Join-Path $PSScriptRoot 'nvlock-daemon.ps1'
$dst  = 'C:\ProgramData\nvlock-daemon.ps1'   # raiz do ProgramData: so admin escreve (o daemon roda elevado)
$bak  = "C:\ProgramData\modo-backup-$task.xml"

Write-Host '== 1/6 pre-checagem (a trava precisa estar integra ANTES de mexer em qualquer coisa)'
foreach ($f in 'C:\ProgramData\nvlock.ps1','C:\ProgramData\nvlock.conf',$src) { if (-not (Test-Path $f)) { throw "faltando: $f" } }
foreach ($t in 'NVIDIA-LockClocks-Boot-Claude','NVIDIA-LockClocks-Claude') {
  $x = Get-ScheduledTask -TaskName $t -ErrorAction Stop
  if ($x.State -eq 'Disabled') { throw "tarefa $t esta DESATIVADA - abortando" }
  Write-Host "   ok: $t ($($x.State))"
}

Write-Host '== 2/6 backup da tarefa atual'
Export-ScheduledTask -TaskName $task | Out-File $bak -Encoding utf8
Write-Host "   $bak"

Write-Host '== 3/6 copiando o daemon'
Copy-Item $src $dst -Force

Write-Host '== 4/6 encerrando GUI antiga / observador (a trava continua pelas tarefas SYSTEM)'
Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" |
  Where-Object { $_.CommandLine -match 'nvlock-gui\.ps1|nvlock-daemon\.ps1|modo-observer' } |
  ForEach-Object { Write-Host "   encerrando PID $($_.ProcessId)"; Stop-Process -Id $_.ProcessId -Force }

Write-Host '== 5/6 apontando a tarefa para o daemon (gatilho, usuario e Highest permanecem)'
$act = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\ProgramData\nvlock-daemon.ps1'
Set-ScheduledTask -TaskName $task -Action $act | Out-Null
Start-ScheduledTask -TaskName $task

Write-Host '== 6/6 verificando (ate 25 s)'
$state = 'C:\ProgramData\modo\state.json'
$ok = $false
for ($i = 0; $i -lt 25; $i++) {
  Start-Sleep 1
  if (Test-Path $state) {
    $s = Get-Content $state -Raw | ConvertFrom-Json
    $age = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - $s.heartbeat
    if ($s.mode -eq 'active' -and $age -lt 10) { $ok = $true; break }
  }
}
if ($ok) {
  Write-Host "OK: daemon ativo (pid $($s.pid)), protegido=$($s.protected), mem_target=$($s.mem_target), auto=$($s.auto)" -ForegroundColor Green
  & 'C:\Windows\System32\nvidia-smi.exe' --query-gpu=pstate,clocks.mem --format=csv,noheader
} else {
  Write-Host 'FALHOU: daemon nao publicou estado ativo. Rodando rollback automatico...' -ForegroundColor Red
  & (Join-Path $PSScriptRoot 'rollback-daemon.ps1')
}
