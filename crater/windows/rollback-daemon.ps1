#Requires -RunAsAdministrator
# Volta a tarefa NVIDIA-ModoGPU-Tray para a GUI antiga (nvlock-gui.ps1 -Tray). Nao toca na trava.
$ErrorActionPreference = 'Stop'
$task = 'NVIDIA-ModoGPU-Tray'
Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" |
  Where-Object { $_.CommandLine -match 'nvlock-daemon\.ps1' } |
  ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
$act = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\ProgramData\nvlock-gui.ps1 -Tray'
Set-ScheduledTask -TaskName $task -Action $act | Out-Null
Start-ScheduledTask -TaskName $task
Write-Host 'Rollback feito: tarefa aponta de novo para nvlock-gui.ps1 e a GUI foi iniciada.' -ForegroundColor Yellow
