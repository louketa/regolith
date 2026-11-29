param(
  [string]$Root     = 'C:\ProgramData\modo',
  [string]$Conf     = 'C:\ProgramData\nvlock.conf',
  [string]$Log      = 'C:\ProgramData\nvlock.log',
  [string]$Smi      = 'C:\Windows\System32\nvidia-smi.exe',
  [switch]$ObserveOnly,   # publica estado; NAO aplica nada, NAO faz AUTO, ignora pedidos
  [switch]$DryRun,        # nada de nvidia-smi -l*, schtasks, registro; tudo vai para dryrun.log
  [int]$MaxTicks = 0      # 0 = infinito (testes usam valor > 0)
)

# ==========================================================================
#  MODO GPU - daemon headless (substitui SO a interface do nvlock-gui.ps1)
#
#  A logica de Apply-Mode / Step-Auto / Disable-Protecao / Toggle-Resume /
#  Read-Saude e copia fiel do nvlock-gui.ps1 v3. NAO altera nvlock.ps1, as
#  tarefas NVIDIA-LockClocks-* nem as chaves de TDR. Pedidos vem de
#  <Root>\req\*.json (whitelist) e o estado sai em <Root>\state.json.
# ==========================================================================

$ErrorActionPreference = 'Continue'
$GPUMIN = 800
$GPUMAX = 2100          # teto de fabrica da placa (padrao e valor seguro de fallback)
$GPUMAX_FLOOR = 1500    # undervolt por teto de clock: NUNCA aceita teto abaixo disso
$MEM_ECO  = 810
$MEM_PERF = 9501
$TAREFAS       = @('NVIDIA-LockClocks-Boot-Claude','NVIDIA-LockClocks-Claude')
$TAREFA_RESUME = 'NVIDIA-LockClocks-Resume-Claude'
$NVKEYS = @('PerfLevelSrc','PowerMizerEnable','PowerMizerLevel','PowerMizerLevelAC')

$AUTO_CARGA_PCT = 40
$AUTO_CARGA_SEG = 4
$AUTO_OCIO_PCT  = 8
$AUTO_OCIO_SEG  = 300

$MODE = if ($DryRun) { 'dryrun' } elseif ($ObserveOnly) { 'observe' } else { 'active' }
$REQ_DIR   = Join-Path $Root 'req'
$STATE     = Join-Path $Root 'state.json'
$DRYLOG    = Join-Path $Root 'dryrun.log'
$ACTIONS_ALLOWED = @('apply_mode','set_auto','toggle_resume','disable_protection','set_gpumax')

$script:AutoOn     = $false
$script:MemAtual   = 0
$script:Aplicando  = $false
$script:Dados      = $null
$script:CargaDesde = $null
$script:OcioDesde  = $null
$script:Saude      = @{ Total=0; Ultimo=$null; Dias='-'; Sete=0 }
$script:UltTdr     = $null
$script:TdrAlert   = $null
$script:Protegido  = $null
$script:ResumeOn   = $false
$script:LastResult = $null
$script:FakeProtegido = $true
$script:FakeResume    = $false

function Now-Str { Get-Date -f 'yyyy-MM-dd HH:mm:ss' }
function Write-Log([string]$m) {
  $line = "$(Now-Str) DAEMON[$MODE]: $m"
  try {
    if ($DryRun) { Add-Content -Path $DRYLOG -Value $line -Encoding ASCII }
    else { Add-Content -Path $Log -Value $line -Encoding UTF8 }
  } catch { }
}

# ---------- CONFIG (identico a GUI) -----------------------------------------
function Get-Conf([string]$chave,[int]$padrao) {
  if (Test-Path $Conf) {
    foreach ($l in Get-Content $Conf) {
      if ($l -match "^\s*$chave\s*=\s*(\d+)\s*$") { return [int]$matches[1] }
    }
  }
  return $padrao
}
function Set-Conf([string]$chave,[int]$valor) {
  if (-not (Test-Path $Conf)) { return }
  $l = @(Get-Content $Conf)
  if ($l -match "^$chave=") { $l = $l -replace "^$chave=\d+$","$chave=$valor" } else { $l += "$chave=$valor" }
  $l | Set-Content $Conf -Encoding UTF8 -Force
}
# Teto do nucleo em vigor: gpumax do conf, mas so se estiver em [FLOOR..2100].
# Qualquer coisa fora da faixa (conf corrompido, valor absurdo) vira 2100 = teto de fabrica.
function Get-GpuMax {
  $v = Get-Conf 'gpumax' $GPUMAX
  if ($v -lt $GPUMAX_FLOOR -or $v -gt $GPUMAX) { return $GPUMAX }
  return $v
}
function Save-Modo([int]$mem) {
  if (-not (Test-Path $Conf)) { return }
  $gm = Get-GpuMax
  $l = Get-Content $Conf
  $l = $l -replace '^gpumin=\d+$',"gpumin=$GPUMIN" -replace '^gpumax=\d+$',"gpumax=$gm"
  $l = $l -replace '^memmin=\d+$',"memmin=$mem"    -replace '^memmax=\d+$',"memmax=$mem"
  $l | Set-Content $Conf -Encoding UTF8 -Force
}

# ---------- NUCLEO (com desvio para DryRun) ---------------------------------
function Invoke-SmiWrite([string[]]$a) {
  if ($DryRun) { Write-Log ("DRYRUN nvidia-smi " + ($a -join ' ')); return 'All done (dryrun)' }
  return (& $Smi @a 2>&1 | Out-String)
}
function Get-NvKey {
  $base='HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
  foreach ($k in (Get-ChildItem $base -ErrorAction SilentlyContinue)) {
    $p = Get-ItemProperty $k.PSPath -ErrorAction SilentlyContinue
    if ($p.DriverDesc -match 'NVIDIA' -or $p.ProviderName -match 'NVIDIA') { return $k.PSPath }
  }
  return $null
}
function Restore-PowerMizer {
  if ($DryRun) { Write-Log 'DRYRUN Restore-PowerMizer'; return }
  $nv = Get-NvKey
  if (-not $nv) { return }
  try {
    Set-ItemProperty $nv -Name PerfLevelSrc      -Value 0x2222 -Type DWord -Force -ErrorAction Stop
    Set-ItemProperty $nv -Name PowerMizerEnable  -Value 0      -Type DWord -Force -ErrorAction Stop
    Set-ItemProperty $nv -Name PowerMizerLevel   -Value 1      -Type DWord -Force -ErrorAction Stop
    Set-ItemProperty $nv -Name PowerMizerLevelAC -Value 1      -Type DWord -Force -ErrorAction Stop
  } catch { Write-Log "falha PowerMizer - $($_.Exception.Message)" }
}
function Set-Tarefas([bool]$ligar) {
  $arg = if ($ligar) {'/ENABLE'} else {'/DISABLE'}
  if ($DryRun) { Write-Log "DRYRUN schtasks $arg"; return }
  foreach ($t in $TAREFAS) { & schtasks.exe /Change /TN $t $arg 2>&1 | Out-Null }
}
function Test-Protegido {
  if ($DryRun) { return $script:FakeProtegido }
  $st = (Get-ScheduledTask -TaskName 'NVIDIA-LockClocks-Claude' -ErrorAction SilentlyContinue).State
  if ($null -eq $st) { return $null }
  return ($st -ne 'Disabled')
}
function Test-Resume {
  if ($DryRun) { return $script:FakeResume }
  return $null -ne (Get-ScheduledTask -TaskName $TAREFA_RESUME -ErrorAction SilentlyContinue)
}

function Toggle-Resume {
  if (Test-Resume) {
    if ($DryRun) { $script:FakeResume = $false } else { & schtasks.exe /Delete /TN $TAREFA_RESUME /F 2>&1 | Out-Null }
    $script:ResumeOn = Test-Resume
    return @{ ok=$true; msg='Protecao de retomada REMOVIDA.' }
  }
  try {
    if ($DryRun) { $script:FakeResume = $true; Write-Log 'DRYRUN Register resume task' }
    else {
      $acao = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\ProgramData\nvlock.ps1'
      $cls  = Get-CimClass -ClassName MSFT_TaskEventTrigger -Namespace Root/Microsoft/Windows/TaskScheduler
      $trg  = New-CimInstance -CimClass $cls -ClientOnly
      $trg.Enabled = $true
      $trg.Subscription = "<QueryList><Query Id='0' Path='System'><Select Path='System'>*[System[Provider[@Name='Microsoft-Windows-Power-Troubleshooter'] and (EventID=1)]]</Select></Query></QueryList>"
      $pri  = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
      Register-ScheduledTask -TaskName $TAREFA_RESUME -Action $acao -Trigger $trg -Principal $pri -Force | Out-Null
    }
    $script:ResumeOn = Test-Resume
    return @{ ok=$true; msg='Protecao de retomada ATIVADA - reaplica ao acordar.' }
  } catch { return @{ ok=$false; msg=('Falhou: ' + $_.Exception.Message) } }
}

function Read-Gpu {
  try {
    $r = (& $Smi --query-gpu=pstate,clocks.gr,clocks.mem,power.draw,temperature.gpu,utilization.gpu --format=csv,noheader,nounits 2>&1 | Out-String).Trim()
    if (-not $r -or $r -match 'not supported|error|Failed') { return $null }
    $p = $r -split ',\s*'
    if ($p.Count -lt 6) { return $null }
    return @{ pstate=$p[0]; core=[int]$p[1]; mem=[int]$p[2]; watt=[double]$p[3]; temp=[int]$p[4]; util=[int]$p[5] }
  } catch { return $null }
}

function Read-Saude {
  try {
    $ev = @(Get-WinEvent -LogName System -FilterXPath "*[System[Provider[@Name='nvlddmkm'] and (EventID=153)]]" -ErrorAction SilentlyContinue)
    $ult = if ($ev.Count) { ($ev | Sort-Object TimeCreated | Select-Object -Last 1).TimeCreated } else { $null }
    $sete = @($ev | Where-Object { $_.TimeCreated -ge (Get-Date).AddDays(-7) }).Count
    $dias = '-'
    if ($ult) { $sp = (Get-Date) - $ult; $dias = "{0}d {1}h" -f [int]$sp.TotalDays, $sp.Hours }
    $script:Saude = @{ Total=$ev.Count; Ultimo=$ult; Dias=$dias; Sete=$sete }
    if ($ult -and $script:UltTdr -and $ult -gt $script:UltTdr) {
      $script:TdrAlert = $ult.ToString('s')
      Write-Log "ALERTA TDR em $ult"
    }
    $script:UltTdr = $ult
  } catch { }
}

# Copia fiel de Apply-Mode da GUI (sem MessageBox/Status de tela).
function Apply-Mode([int]$mem,[bool]$auto) {
  if ($script:Aplicando) { return @{ ok=$false; msg='Ja aplicando outro modo.' } }
  if ($mem -ne $MEM_ECO -and $mem -ne $MEM_PERF) { return @{ ok=$false; msg="Memoria $mem fora da whitelist." } }
  $nome = if ($mem -eq $MEM_ECO) {'ECONOMIA'} else {'DESEMPENHO'}
  $script:Aplicando = $true
  $ok = $false
  try {
    $tag = if ($auto) {'AUTO'} else {'GUI'}
    Save-Modo $mem
    Set-Tarefas $true
    Restore-PowerMizer
    $gm = Get-GpuMax
    for ($i=1; $i -le 15; $i++) {
      $a = Invoke-SmiWrite @('-lgc',"$GPUMIN,$gm")
      $b = Invoke-SmiWrite @('-lmc',"$mem,$mem")
      if ($a -match 'All done' -and $b -match 'All done') { $ok = $true; break }
      Start-Sleep -Milliseconds 700
    }
    "$(Now-Str) $tag -> $nome (mem=$mem) ok=$ok [daemon:$MODE]" | ForEach-Object { if ($DryRun) { Add-Content $DRYLOG $_ } else { Add-Content $Log $_ } }
  } finally { $script:Aplicando = $false }
  $script:MemAtual   = Get-Conf 'memmin' 0
  $script:CargaDesde = $null
  $script:OcioDesde  = $null
  if ($ok) {
    $txt = if ($auto) { "AUTO trocou para $nome." } else { "$nome aplicado e salvo." }
    return @{ ok=$true; msg=$txt }
  }
  return @{ ok=$false; msg='Falhou - o driver nao aceitou. Tente novamente.' }
}

# Undervolt por teto de clock: muda SO o teto do nucleo (gpumax). Piso, memoria, tarefas,
# PowerMizer e chaves de TDR nao sao tocados. Teto menor = menos tensao, nunca mais instavel.
# Se o driver recusar, o conf volta ao valor anterior.
function Set-GpuMax([int]$mhz) {
  if ($mhz -lt $GPUMAX_FLOOR -or $mhz -gt $GPUMAX) { return @{ ok=$false; msg="Teto $mhz MHz fora da faixa $GPUMAX_FLOOR-$GPUMAX." } }
  if ($script:Aplicando) { return @{ ok=$false; msg='Ja aplicando outro modo.' } }
  if (-not (Test-Path $Conf)) { return @{ ok=$false; msg='nvlock.conf nao encontrado.' } }
  $script:Aplicando = $true
  $ok = $false
  try {
    $old = Get-GpuMax
    Set-Conf 'gpumax' $mhz
    for ($i=1; $i -le 15; $i++) {
      $a = Invoke-SmiWrite @('-lgc',"$GPUMIN,$mhz")
      if ($a -match 'All done') { $ok = $true; break }
      Start-Sleep -Milliseconds 700
    }
    if (-not $ok) {
      Set-Conf 'gpumax' $old
      $r = Invoke-SmiWrite @('-lgc',"$GPUMIN,$old")
      Write-Log "set_gpumax $mhz FALHOU - voltou a $old ($($r.Trim()))"
    } else { Write-Log "set_gpumax teto do nucleo $old -> $mhz MHz" }
  } finally { $script:Aplicando = $false }
  if ($ok) { return @{ ok=$true; msg="Teto do nucleo em $mhz MHz." } }
  return @{ ok=$false; msg='Falhou - o driver nao aceitou. Teto anterior mantido.' }
}

function Disable-Protecao {
  $script:AutoOn = $false; Set-Conf 'auto' 0
  Set-Tarefas $false
  if ($DryRun) { Write-Log 'DRYRUN -rgc/-rmc/registro' }
  else {
    & $Smi -rgc 2>&1 | Out-Null
    & $Smi -rmc 2>&1 | Out-Null
    $nv = Get-NvKey
    if ($nv) { foreach ($v in $NVKEYS) { Remove-ItemProperty -Path $nv -Name $v -Force -ErrorAction SilentlyContinue } }
  }
  Write-Log 'PROTECAO DESLIGADA (pedido do TUI com confirmacao)'
  $script:Protegido = Test-Protegido
  return @{ ok=$true; msg='PROTECAO DESLIGADA. AUTO tambem foi desligado.' }
}

# ---------- AUTO (mesmos limiares da GUI, baseado em tempo) ------------------
function Step-Auto {
  if ($ObserveOnly -or -not $script:AutoOn -or $script:Aplicando -or -not $script:Dados) { return }
  $u = $script:Dados.util
  $agora = Get-Date
  if ($u -ge $AUTO_CARGA_PCT) {
    $script:OcioDesde = $null
    if (-not $script:CargaDesde) { $script:CargaDesde = $agora }
    if ((($agora - $script:CargaDesde).TotalSeconds -ge $AUTO_CARGA_SEG) -and $script:MemAtual -ne $MEM_PERF) {
      $script:CargaDesde = $null; [void](Apply-Mode $MEM_PERF $true)
    }
  } elseif ($u -le $AUTO_OCIO_PCT) {
    $script:CargaDesde = $null
    if (-not $script:OcioDesde) { $script:OcioDesde = $agora }
    if ((($agora - $script:OcioDesde).TotalSeconds -ge $AUTO_OCIO_SEG) -and $script:MemAtual -ne $MEM_ECO) {
      $script:OcioDesde = $null; [void](Apply-Mode $MEM_ECO $true)
    }
  } else { $script:CargaDesde = $null; $script:OcioDesde = $null }
}

# ---------- PEDIDOS (whitelist) ----------------------------------------------
function Handle-Request($file) {
  $id = $file.BaseName
  $res = @{ ok=$false; msg='pedido invalido' }
  try {
    if ($file.Length -gt 4096) { throw 'pedido grande demais' }
    $raw = Get-Content $file.FullName -Raw -ErrorAction Stop
    $req = $raw | ConvertFrom-Json -ErrorAction Stop
    if ($req.id) { $id = [string]$req.id }
    $act = [string]$req.action
    if ($ACTIONS_ALLOWED -notcontains $act) { throw "acao '$act' nao permitida" }
    switch ($act) {
      'apply_mode' {
        $m = 0
        if (-not [int]::TryParse([string]$req.mem, [ref]$m)) { throw 'mem invalida' }
        $res = Apply-Mode $m $false
      }
      'set_auto' {
        $on = [bool]$req.on
        $script:AutoOn = $on
        Set-Conf 'auto' $(if ($on) {1} else {0})
        $script:CargaDesde=$null; $script:OcioDesde=$null
        $res = @{ ok=$true; msg=$(if ($on) {'Modo AUTOMATICO ligado.'} else {'Modo AUTOMATICO desligado.'}) }
      }
      'set_gpumax' {
        $m = 0
        if (-not [int]::TryParse([string]$req.mhz, [ref]$m)) { throw 'mhz invalido' }
        $res = Set-GpuMax $m
      }
      'toggle_resume' { $res = Toggle-Resume }
      'disable_protection' {
        if ([string]$req.confirm -ne 'DESLIGAR') { throw 'confirmacao ausente' }
        $res = Disable-Protecao
      }
    }
  } catch { $res = @{ ok=$false; msg=[string]$_.Exception.Message } }
  Write-Log "pedido $id -> ok=$($res.ok) $($res.msg)"
  $script:LastResult = @{ id=$id; ok=[bool]$res.ok; msg=[string]$res.msg; at=(Now-Str) }
  Remove-Item $file.FullName -Force -ErrorAction SilentlyContinue
}

function Process-Requests {
  if (-not (Test-Path $REQ_DIR)) { return $false }
  $files = @(Get-ChildItem $REQ_DIR -Filter '*.json' -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime)
  if ($files.Count -eq 0) { return $false }
  foreach ($f in $files) {
    if ($ObserveOnly) {
      Write-Log "OBSERVE ignorou pedido $($f.Name)"
      Remove-Item $f.FullName -Force -ErrorAction SilentlyContinue
      $script:LastResult = @{ id=$f.BaseName; ok=$false; msg='daemon em modo observador - pedido ignorado'; at=(Now-Str) }
    } else { Handle-Request $f }
  }
  return $true
}

# ---------- ESTADO ----------------------------------------------------------
function Publish-State {
  $s = $script:Saude
  $obj = [ordered]@{
    version     = 1
    mode        = $MODE
    pid         = $PID
    heartbeat   = [int64]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds())
    gpu         = $script:Dados
    mem_target  = $script:MemAtual
    auto        = $script:AutoOn
    gpu_max     = (Get-GpuMax)
    protected   = $script:Protegido
    resume      = $script:ResumeOn
    health      = [ordered]@{
      total = $s.Total; seven_days = $s.Sete; since_text = $s.Dias
      last = $(if ($s.Ultimo) { $s.Ultimo.ToString('s') } else { $null })
    }
    tdr_alert   = $script:TdrAlert
    last_result = $script:LastResult
  }
  $json = $obj | ConvertTo-Json -Depth 6 -Compress
  $tmp = "$STATE.tmp"
  [System.IO.File]::WriteAllText($tmp, $json, (New-Object System.Text.UTF8Encoding($false)))
  Move-Item -Path $tmp -Destination $STATE -Force
}

# ---------- INICIO ------------------------------------------------------------
New-Item -ItemType Directory -Path $REQ_DIR -Force | Out-Null

# instancia unica (observador usa mutex proprio para poder coexistir com a GUI)
$mutexName = if ($ObserveOnly -or $DryRun) { "Local\ModoGpuDaemon-$MODE-" + ($Root -replace '[^A-Za-z0-9]','_') } else { 'Global\ModoGpuDaemon' }
$script:Mutex = $null
try {
  $script:Mutex = New-Object System.Threading.Mutex($false, $mutexName)
  if (-not $script:Mutex.WaitOne(0, $false)) { Write-Log 'ja existe outra instancia - saindo'; exit 0 }
} catch [System.Threading.AbandonedMutexException] { }

# no modo ativo nunca coexiste com a GUI antiga (evita AUTO duplo)
if ($MODE -eq 'active') {
  $gui = @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" -ErrorAction SilentlyContinue |
           Where-Object { $_.CommandLine -match 'nvlock-gui\.ps1' })
  if ($gui.Count -gt 0) { Write-Log "GUI antiga (PID $($gui[0].ProcessId)) em execucao - daemon ativo se recusa a iniciar"; exit 3 }
}

Write-Log "iniciado (pid=$PID root=$Root)"
$script:AutoOn   = (Get-Conf 'auto' 0) -eq 1
$script:MemAtual = Get-Conf 'memmin' 0
$script:Protegido = Test-Protegido
$script:ResumeOn  = Test-Resume
Read-Saude
$script:UltTdr = $script:Saude.Ultimo
$script:Dados = Read-Gpu
Publish-State

$UltGpu = Get-Date; $UltLento = Get-Date; $UltSaude = Get-Date
$tick = 0
while ($true) {
  Start-Sleep -Milliseconds 1000
  $tick++
  $agora = Get-Date
  $mudou = Process-Requests
  if ($mudou -or (($agora - $UltGpu).TotalSeconds -ge 4)) {
    $UltGpu = $agora
    $script:Dados = Read-Gpu
    Step-Auto
    if (($agora - $UltLento).TotalSeconds -ge 30) {
      $UltLento = $agora
      $script:Protegido = Test-Protegido; $script:ResumeOn = Test-Resume
      $script:MemAtual = Get-Conf 'memmin' 0
      $script:AutoOn = (Get-Conf 'auto' 0) -eq 1
    }
    if (($agora - $UltSaude).TotalSeconds -ge 300) { $UltSaude = $agora; Read-Saude }
    Publish-State
  }
  if ($MaxTicks -gt 0 -and $tick -ge $MaxTicks) { break }
}
Write-Log 'encerrado'
