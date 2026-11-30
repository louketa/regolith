# regolith (Windows): sobe o Zebar (sidebar) e mantém a barra de tarefas nativa escondida enquanto o Zebar estiver
# rodando. Se o Zebar fechar, a barra nativa volta sozinha.
# Sentinela de jogos: quando um jogo vira a janela em primeiro plano, o Zebar é fechado (libera ~850 MB de RAM) e volta
# sozinho ~20 s depois que o jogo fecha. Detecção (só a janela em primeiro plano):
#   1. o .exe está em game-exes.txt (lista sua, um nome por linha)
#   2. o .exe está numa pasta de jogos: bibliotecas da Steam, Epic e as pastas em game-dirs.txt (uma por linha)
#   3. tela cheia exclusiva (D3D) ou janela sem borda cobrindo o monitor inteiro (jogos "sem bordas"), exceto os
#      programas de game-ignore.txt e uma lista fixa (navegadores, players, editores, WezTerm...)
# Jogo em janela comum, fora dessas regras, só é pego se o .exe estiver em game-exes.txt.
# Modo desempenho profundo: ver o bloco "Modo desempenho profundo" mais abaixo (liga/desliga pela aba GPU do regolith).
# Log: sentinel.log, na mesma pasta.
# Para parar de vez: feche este processo (powershell com start-shell.ps1) e apague a entrada "RegolithShell" em
# HKCU\Software\Microsoft\Windows\CurrentVersion\Run.
$zebar = 'C:\Program Files\glzr.io\Zebar\zebar.exe'
# Interruptor do regolith (Configurações > Zebar): o arquivo existe = Zebar ligado. Sem o arquivo (padrão) o Zebar fica
# desligado, a barra nativa fica ativa (veja [Tray]::Apply) e este script não sobe o Zebar nem no login nem depois de um jogo.
$zebarOn = 'C:\ProgramData\modo\zebar.on'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class Tray {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string w);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  public static void Apply(bool show) {
    foreach (string cls in new[] { "Shell_TrayWnd", "Shell_SecondaryTrayWnd" }) {
      IntPtr h = IntPtr.Zero;
      while ((h = FindWindowEx(IntPtr.Zero, h, cls, null)) != IntPtr.Zero) {
        if (show && !IsWindowVisible(h)) ShowWindow(h, 8);
        if (!show && IsWindowVisible(h)) ShowWindow(h, 0);
      }
    }
  }
}
'@

# --- GPU na sidebar: lê o nvidia-smi só quando NÃO há jogo/tela cheia em primeiro plano ---
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class Game {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("shell32.dll")] public static extern int SHQueryUserNotificationState(out int state);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int index);
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(int access, bool inherit, int pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool QueryFullProcessImageName(IntPtr h, int flags, StringBuilder sb, ref int size);
  public static string ImagePath(int pid) {
    IntPtr h = OpenProcess(0x1000, false, pid);   // PROCESS_QUERY_LIMITED_INFORMATION
    if (h == IntPtr.Zero) return null;
    try {
      var sb = new StringBuilder(1024); int n = sb.Capacity;
      return QueryFullProcessImageName(h, 0, sb, ref n) ? sb.ToString() : null;
    } finally { CloseHandle(h); }
  }
}
'@
$cfgDir = Join-Path $env:USERPROFILE '.config\regolith'
$deskSrc = Join-Path $cfgDir 'deskctl.cs'
$deskExe = Join-Path $cfgDir 'deskctl.exe'
if ((Test-Path $deskSrc) -and (-not (Test-Path $deskExe) -or (Get-Item $deskSrc).LastWriteTime -gt (Get-Item $deskExe).LastWriteTime)) {
    $csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    if (Test-Path $csc) { & $csc /nologo /optimize /target:winexe /out:$deskExe $deskSrc | Out-Null }
}
# taskd.exe: barra de tarefas do Zebar (lista janelas, acompanha cópias, mantém a barra nativa escondida)
$taskSrc = Join-Path $cfgDir 'taskd.cs'
$taskExe = Join-Path $cfgDir 'taskd.exe'
if ((Test-Path $taskSrc) -and (-not (Test-Path $taskExe) -or (Get-Item $taskSrc).LastWriteTime -gt (Get-Item $taskExe).LastWriteTime)) {
    Stop-Process -Name taskd -Force -ErrorAction SilentlyContinue
    $csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    $wpf = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\WPF'
    if (Test-Path $csc) { & $csc /nologo /optimize /target:winexe /lib:$wpf /r:System.Drawing.dll /r:System.Windows.Forms.dll /r:UIAutomationClient.dll /r:UIAutomationTypes.dll /out:$taskExe $taskSrc | Out-Null }
}
$zebarDir = Join-Path $env:USERPROFILE '.glzr\zebar\regolith'
$gpuFile = Join-Path $zebarDir 'gpu.json'
try {
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    [IO.File]::WriteAllText((Join-Path $zebarDir 'cpu.json'), (@{ name = $cpu.Name.Trim(); baseMhz = [int]$cpu.MaxClockSpeed } | ConvertTo-Json -Compress))
} catch {}
function Read-List($file) {
    if (-not (Test-Path $file)) { return @() }
    @(Get-Content $file | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })
}
# cria os arquivos de lista com instruções, se faltarem
foreach ($f in @(
        @('game-exes.txt', "# Nomes de .exe de jogos (um por linha). Ex.: deadisland2-win64-shipping.exe`r`n# Use para jogos em janela comum, que a detecção por tela cheia não pega."),
        @('game-dirs.txt', "# Pastas onde ficam seus jogos (uma por linha). Tudo que rodar de dentro delas conta como jogo.`r`n# Ex.: F:\torrents`r`n# (Steam e Epic já são lidas sozinhas.)"),
        @('game-ignore.txt', "# .exe que NUNCA contam como jogo, mesmo em tela cheia (um por linha). Ex.: meuplayer.exe"))) {
    $path = Join-Path $cfgDir $f[0]
    if (-not (Test-Path $path)) { try { [IO.File]::WriteAllText($path, $f[1] + "`r`n") } catch {} }
}
$ignoreFixed = 'chrome.exe', 'msedge.exe', 'firefox.exe', 'brave.exe', 'opera.exe', 'vivaldi.exe', 'vlc.exe', 'mpv.exe',
    'mpc-hc64.exe', 'mpc-hc.exe', 'potplayermini64.exe', 'wezterm-gui.exe', 'code.exe', 'spotify.exe', 'discord.exe',
    'obs64.exe', 'blender.exe', 'adobe premiere pro.exe', 'photoshop.exe', 'explorer.exe', 'taskmgr.exe', 'phpstorm64.exe',
    'devenv.exe', 'teams.exe', 'zoom.exe', 'whatsapp.exe', 'zebar.exe', 'msedgewebview2.exe', 'applicationframehost.exe',
    'comfy desktop.exe', 'antigravity.exe'
function Get-GameDirs {
    $dirs = New-Object System.Collections.Generic.List[string]
    $vdf = 'C:\Program Files (x86)\Steam\steamapps\libraryfolders.vdf'
    if (Test-Path $vdf) {
        Select-String -Path $vdf -Pattern '"path"\s+"([^"]+)"' | ForEach-Object {
            $dirs.Add(([IO.Path]::Combine(($_.Matches[0].Groups[1].Value -replace '\\\\', '\'), 'steamapps\common')))
        }
    }
    Get-ChildItem 'C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests\*.item' -ErrorAction SilentlyContinue | ForEach-Object {
        try { $l = (Get-Content $_ -Raw | ConvertFrom-Json).InstallLocation; if ($l -and $l -notmatch '\\UE_') { $dirs.Add($l) } } catch {}
    }
    foreach ($d in Read-List (Join-Path $cfgDir 'game-dirs.txt')) { $dirs.Add($d) }
    @($dirs | Where-Object { $_ } | ForEach-Object { $_.TrimEnd('\').ToLowerInvariant() + '\' } | Sort-Object -Unique)
}
$gameExes = @(Read-List (Join-Path $cfgDir 'game-exes.txt') | ForEach-Object { $_.ToLowerInvariant() })
$ignoreExes = @($ignoreFixed + (Read-List (Join-Path $cfgDir 'game-ignore.txt')) | ForEach-Object { $_.ToLowerInvariant() })
$gameDirs = Get-GameDirs
$listsLoaded = Get-Date

$sentinelLog = Join-Path $cfgDir 'sentinel.log'
function Write-Log($msg) {
    try {
        if ((Test-Path $sentinelLog) -and (Get-Item $sentinelLog).Length -gt 200KB) { Remove-Item $sentinelLog -Force }
        Add-Content -Path $sentinelLog -Value ("{0:yyyy-MM-dd HH:mm:ss} {1}" -f (Get-Date), $msg)
    } catch {}
}

# janela em primeiro plano que parece jogo: @{ Pid; Name; Reason } ou $null
function Get-ForegroundGame {
    $h = [Game]::GetForegroundWindow()
    if ($h -eq [IntPtr]::Zero) { return $null }
    $fpid = 0
    [void][Game]::GetWindowThreadProcessId($h, [ref]$fpid)
    if ($fpid -le 0) { return $null }
    $path = [Game]::ImagePath($fpid)
    if (-not $path) { return $null }
    $lp = $path.ToLowerInvariant()
    $name = [IO.Path]::GetFileName($lp)
    if ($script:gameExes -contains $name) { return @{ Pid = $fpid; Name = $name; Reason = 'game-exes.txt'; Deep = $true } }
    foreach ($d in $script:gameDirs) { if ($lp.StartsWith($d)) { return @{ Pid = $fpid; Name = $name; Reason = "pasta de jogos ($d)"; Deep = $true } } }
    if ($script:ignoreExes -contains $name) { return $null }
    $state = 0
    [void][Game]::SHQueryUserNotificationState([ref]$state)
    if ($state -eq 3) { return @{ Pid = $fpid; Name = $name; Reason = 'tela cheia exclusiva (D3D)' } }
    $sb = New-Object System.Text.StringBuilder 64
    [void][Game]::GetClassName($h, $sb, 64)
    if ($sb.ToString() -in 'Progman', 'WorkerW', 'Shell_TrayWnd') { return $null }
    if (([Game]::GetWindowLong($h, -16) -band 0xC00000) -eq 0xC00000) { return $null }   # tem barra de título: janela comum
    $r = New-Object Game+RECT
    [void][Game]::GetWindowRect($h, [ref]$r)
    $b = [System.Windows.Forms.Screen]::FromHandle($h).Bounds
    if ($r.L -le $b.Left -and $r.T -le $b.Top -and $r.R -ge $b.Right -and $r.B -ge $b.Bottom) {
        return @{ Pid = $fpid; Name = $name; Reason = 'janela sem borda cobrindo o monitor' }
    }
    return $null
}
function Test-Gaming { $script:gameMode -or ($null -ne (Get-ForegroundGame)) }
$desktopsFile = Join-Path $zebarDir 'desktops.json'
$lastDesktops = ''
function Update-Desktops {
    $k = 'HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops'
    $ids = [Microsoft.Win32.Registry]::GetValue($k, 'VirtualDesktopIDs', $null)
    $cur = [Microsoft.Win32.Registry]::GetValue($k, 'CurrentVirtualDesktop', $null)
    $count = if ($ids) { [int]($ids.Length / 16) } else { 1 }
    $index = 1
    if ($ids -and $cur) {
        for ($i = 0; $i -lt $count; $i++) {
            if ([Linq.Enumerable]::SequenceEqual([byte[]]$ids[($i * 16)..($i * 16 + 15)], [byte[]]$cur)) { $index = $i + 1; break }
        }
    }
    $json = (@{ count = $count; current = $index } | ConvertTo-Json -Compress)
    if ($json -ne $script:lastDesktops) {
        $script:lastDesktops = $json
        try { [IO.File]::WriteAllText($desktopsFile, $json) } catch {}
    }
}

function Update-Gpu {
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $obj = @{ ts = $now; off = $true }
    if (-not (Test-Gaming)) {
        $line = (& 'C:\Windows\System32\nvidia-smi.exe' --query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw,clocks.sm --format=csv,noheader,nounits 2>$null | Select-Object -First 1)
        $f = if ($line) { $line -split ',\s*' } else { @() }
        if ($f.Count -ge 7 -and $f[1] -match '^\d+$') {
            $inv = [Globalization.CultureInfo]::InvariantCulture
            $obj = @{
                ts = $now; off = $false; name = $f[0]
                util = [int]$f[1]; memUsed = [int]$f[2]; memTotal = [int]$f[3]; temp = [int]$f[4]
                power = [double]::Parse($f[5], $inv); clock = [int]$f[6]
            }
        }
    }
    try { [IO.File]::WriteAllText($gpuFile, ($obj | ConvertTo-Json -Compress)) } catch {}
}

function Start-Taskd {
    if ((Test-Path $taskExe) -and -not (Get-Process taskd -ErrorAction SilentlyContinue)) { Start-Process $taskExe -WindowStyle Hidden }
}
function Start-Shell {
    if (-not (Test-Path $zebarOn)) { return }
    if (-not (Get-Process zebar -ErrorAction SilentlyContinue)) {
        Start-Process $zebar
        Start-Sleep -Seconds 3
    }
    Start-Taskd
}
function Stop-Shell {
    Stop-Process -Name taskd -Force -ErrorAction SilentlyContinue   # sem Zebar não há barra de tarefas para alimentar
    Stop-Process -Name zebar -Force -ErrorAction SilentlyContinue   # leva os WebView2 junto
}

# --- Modo desempenho profundo (switch na aba GPU do regolith: existe o arquivo deepmode.on = ligado) ---
# Só dispara com detecção confiável (game-exes.txt ou pasta de jogos), nunca pela heurística de tela cheia.
# Ao entrar: plano de energia máximo, Game Mode, fecha OneDrive, navegadores e apps de fundo (Spotify, WebView2...), GPU em performance (se o AUTOMÁTICO do
# daemon estiver desligado) e, por último, wsl --shutdown. Ao sair desfaz o que dá (energia, Game Mode, OneDrive, GPU);
# navegadores e WSL não voltam sozinhos (o WSL sobe quando você abrir um terminal).
# Este script é um processo do Windows, independente do WSL: derrubar o WSL não afeta o sentinela, e todos os arquivos
# dele ficam no lado Windows. Estado para desfazer (inclusive depois de queda do sentinela): deepmode-state.json.
$modoDir = 'C:\ProgramData\modo'
$deepFlag = Join-Path $modoDir 'deepmode.on'
$deepStateFile = Join-Path $cfgDir 'deepmode-state.json'
$deepBrowsers = 'chrome', 'msedge', 'firefox', 'brave', 'opera', 'vivaldi'
# apps que só gastam RAM durante o jogo (não voltam sozinhos); Steam fica de fora: fecha-lo derruba o jogo
$deepApps = 'Spotify', 'msedgewebview2', 'PhoneExperienceHost', 'Widgets', 'WidgetService'
$gpuMemPerf = 9501
$planUltimate = '0bd6c14e-ac25-40df-b7ba-2e5d349204cf'
$planHigh = '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c'
$gameBarKey = 'HKCU:\Software\Microsoft\GameBar'

function Get-ActivePlan {
    $m = [regex]::Match([string](& powercfg.exe /getactivescheme 2>$null), '[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}')
    if ($m.Success) { $m.Value.ToLowerInvariant() } else { $null }
}
function Get-GpuDaemon {
    try {
        $st = (Get-Content (Join-Path $modoDir 'state.json') -Raw -ErrorAction Stop).TrimStart([char]0xFEFF) | ConvertFrom-Json
        $age = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - [int64]$st.heartbeat
        if ($st.mode -eq 'active' -and $age -le 15) { return $st }
    } catch {}
    $null
}
function Send-GpuMode([int]$mem) {
    $reqDir = Join-Path $modoDir 'req'
    if (-not (Test-Path $reqDir)) { return }
    $id = 'sentinel-' + [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $tmp = Join-Path $reqDir "$id.tmp"
    [IO.File]::WriteAllText($tmp, (@{ action = 'apply_mode'; mem = $mem; id = $id } | ConvertTo-Json -Compress))
    Move-Item $tmp (Join-Path $reqDir "$id.json") -Force
}
function Enter-DeepMode {
    $snap = @{ plan = $null; gameMode = $null; oneDrive = $null; gpuMem = $null }
    try {
        $cur = Get-ActivePlan
        $want = if ((& powercfg.exe /list 2>$null) -match $planUltimate) { $planUltimate } else { $planHigh }
        if ($cur -and $cur -ne $want) { $snap.plan = $cur; & powercfg.exe /setactive $want 2>$null }
    } catch { Write-Log "deep: energia falhou: $_" }
    try {
        $gm = (Get-ItemProperty $gameBarKey -ErrorAction SilentlyContinue).AutoGameModeEnabled
        if ($gm -ne 1) {
            $snap.gameMode = if ($null -eq $gm) { -1 } else { [int]$gm }
            if (-not (Test-Path $gameBarKey)) { New-Item $gameBarKey -Force | Out-Null }
            Set-ItemProperty $gameBarKey -Name AutoGameModeEnabled -Value 1 -Type DWord
        }
    } catch { Write-Log "deep: game mode falhou: $_" }
    try {
        $od = Get-Process OneDrive -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($od -and $od.Path) { $snap.oneDrive = $od.Path; Stop-Process -Name OneDrive -Force -ErrorAction SilentlyContinue }
    } catch { Write-Log "deep: onedrive falhou: $_" }
    try {
        $d = Get-GpuDaemon
        if ($d -and -not $d.auto -and [int]$d.mem_target -ne $gpuMemPerf) {
            $snap.gpuMem = [int]$d.mem_target
            Send-GpuMode $gpuMemPerf
        }
    } catch { Write-Log "deep: gpu falhou: $_" }
    try { [IO.File]::WriteAllText($deepStateFile, ($snap | ConvertTo-Json -Compress)) } catch {}
    try {
        $procs = @(Get-Process -Name $deepBrowsers -ErrorAction SilentlyContinue)
        foreach ($p in $procs) { if ($p.MainWindowHandle -ne 0) { [void]$p.CloseMainWindow() } }   # fecha com jeito (sessão restaura)
        $deadline = (Get-Date).AddSeconds(6)
        while ((Get-Date) -lt $deadline -and (Get-Process -Name $deepBrowsers -ErrorAction SilentlyContinue)) { Start-Sleep -Milliseconds 300 }
        Stop-Process -Name $deepBrowsers -Force -ErrorAction SilentlyContinue                    # sobras (processos de fundo)
    } catch { Write-Log "deep: navegadores falhou: $_" }
    try { Stop-Process -Name $deepApps -Force -ErrorAction SilentlyContinue } catch { Write-Log "deep: apps falhou: $_" }
    try { & (Join-Path $env:WINDIR 'System32\wsl.exe') --shutdown 2>$null | Out-Null } catch { Write-Log "deep: wsl falhou: $_" }
    Write-Log 'deep: modo profundo ligado (energia, game mode, onedrive, gpu, navegadores, apps, wsl)'
}
function Exit-DeepMode {
    if (-not (Test-Path $deepStateFile)) { return }
    try {
        $snap = Get-Content $deepStateFile -Raw | ConvertFrom-Json
        if ($snap.plan) { & powercfg.exe /setactive $snap.plan 2>$null }
        if ($null -ne $snap.gameMode) {
            if ([int]$snap.gameMode -lt 0) { Remove-ItemProperty $gameBarKey -Name AutoGameModeEnabled -ErrorAction SilentlyContinue }
            else { Set-ItemProperty $gameBarKey -Name AutoGameModeEnabled -Value ([int]$snap.gameMode) -Type DWord }
        }
        if ($snap.oneDrive -and (Test-Path $snap.oneDrive) -and -not (Get-Process OneDrive -ErrorAction SilentlyContinue)) {
            Start-Process $snap.oneDrive -ArgumentList '/background'
        }
        if ($null -ne $snap.gpuMem) {
            $d = Get-GpuDaemon
            if ($d -and -not $d.auto) { Send-GpuMode ([int]$snap.gpuMem) }
        }
        Write-Log 'deep: configurações restauradas'
    } catch { Write-Log "deep: restaurar falhou: $_" }
    Remove-Item $deepStateFile -Force -ErrorAction SilentlyContinue
}

Exit-DeepMode   # sentinela caiu no meio de um jogo? desfaz agora
Start-Shell

$gameMode = $false
$deepActive = $false
$gamePid = 0
$gameStart = $null
$gameSince = Get-Date
$lastWhy = Get-Date
$graceUntil = [DateTime]::MinValue
$graceSeconds = 20
$wasShell = $true
$running = $true
$tick = 0
while ($true) {
  try {
    if ($tick % 30 -eq 0) {                                                                       # ~3 s
        $running = [bool](Get-Process zebar -ErrorAction SilentlyContinue)
        if ($running -and -not $gameMode) { Start-Taskd }
        if ($gameMode -and $running) { Stop-Process -Name taskd -Force -ErrorAction SilentlyContinue }
    }
    if ($tick % 3 -eq 0) { [Tray]::Apply(-not $running) }                                         # ~0,3 s

    if ($tick % 10 -eq 0) {                                                                       # ~1 s: sentinela
        $fg = Get-ForegroundGame
        if (-not $gameMode) {
            if ($fg) {
                $gameMode = $true; $gamePid = $fg.Pid; $graceUntil = (Get-Date).AddSeconds($graceSeconds)
                $gameStart = (Get-Process -Id $gamePid -ErrorAction SilentlyContinue).StartTime; $gameSince = Get-Date; $lastWhy = Get-Date
                $wasShell = [bool](Get-Process zebar -ErrorAction SilentlyContinue)
                Write-Log "jogo: $($fg.Name) (pid $($fg.Pid)) - $($fg.Reason) -> fechando o zebar"
                Stop-Shell
                $running = $false
                if ($fg.Deep -and (Test-Path $deepFlag)) { $deepActive = $true; try { Enter-DeepMode } catch { Write-Log "deep: erro: $_" } }
            }
        } else {
            if ($fg) {
                if ($fg.Pid -ne $gamePid) { $gameStart = (Get-Process -Id $fg.Pid -ErrorAction SilentlyContinue).StartTime }
                $gamePid = $fg.Pid; $graceUntil = (Get-Date).AddSeconds($graceSeconds)
                if (((Get-Date) - $lastWhy).TotalMinutes -ge 10) { $lastWhy = Get-Date; Write-Log "modo jogo ha $([int]((Get-Date) - $gameSince).TotalMinutes) min, segurado por: $($fg.Name) (pid $($fg.Pid)) - $($fg.Reason)" }
            }
            elseif ($gamePid -gt 4 -and ($gp = Get-Process -Id $gamePid -ErrorAction SilentlyContinue) -and ($null -eq $gameStart -or $gp.StartTime -eq $gameStart)) { $graceUntil = (Get-Date).AddSeconds($graceSeconds) }   # jogo vivo em segundo plano (alt-tab); StartTime evita PID reaproveitado
            elseif ((Get-Date) -gt $graceUntil) {
                $gameMode = $false
                Write-Log 'jogo terminou -> religando o zebar'
                if ($deepActive) { $deepActive = $false; try { Exit-DeepMode } catch { Write-Log "deep: erro: $_" } }
                if ($wasShell) { Start-Shell }
                $running = [bool](Get-Process zebar -ErrorAction SilentlyContinue)
                if ((Get-Date) -gt $listsLoaded.AddMinutes(10)) { $gameDirs = Get-GameDirs; $listsLoaded = Get-Date }
            }
        }
    }

    if (-not $gameMode) {
        Update-Desktops                                                                           # ~0,1 s; só grava quando muda
        if ($tick % 50 -eq 0) { Update-Gpu }                                                      # ~5 s
    }
  } catch { Write-Log "erro no ciclo (segue rodando): $_" }
    $tick++
    Start-Sleep -Milliseconds 100
}
