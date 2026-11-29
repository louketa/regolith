// regolith (Windows): barra de tarefas do Zebar. Compilado em taskd.exe pelo start-shell.ps1 (csc do .NET Framework).
//
//   taskd.exe              daemon (uma instância só):
//                            1. lista as janelas abertas (como a barra nativa) e grava windows.json + icons.json
//                            2. acompanha as cópias/movimentações do Explorer (janela "7% concluído") com velocidade e tempo
//                         (esconder a barra nativa é com o start-shell.ps1: esconder na hora atrapalha o menu Iniciar)
//   taskd.exe -Focus N     traz a janela N para frente (se já estiver na frente, minimiza)
//   taskd.exe -Preview Y X N...  mostra miniaturas das janelas N... ao lado da barra (Y/X em pixels de tela)
//   taskd.exe -Hide        esconde as miniaturas
//   taskd.exe -Close N     fecha a janela N
//   taskd.exe -Min N       minimiza a janela N
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Pipes;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Automation;
using System.Windows.Forms;

static class TaskD {
  delegate bool EnumProc(IntPtr h, IntPtr l);

  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, EnumProc p, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool AttachThreadInput(int a, int b, bool attach);
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte sc, int flags, int extra);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern uint RegisterWindowMessage(string s);
  [DllImport("user32.dll")] static extern bool RegisterShellHookWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool DeregisterShellHookWindow(IntPtr h);
  [DllImport("kernel32.dll")] static extern int GetCurrentThreadId();
  [DllImport("psapi.dll")] static extern bool EmptyWorkingSet(IntPtr h);
  [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h, int i, int v);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
  [DllImport("user32.dll")] static extern short GetAsyncKeyState(int vk);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out PT p);
  [DllImport("dwmapi.dll")] static extern int DwmRegisterThumbnail(IntPtr dest, IntPtr src, out IntPtr thumb);
  [DllImport("dwmapi.dll")] static extern int DwmUnregisterThumbnail(IntPtr thumb);
  [DllImport("dwmapi.dll")] static extern int DwmUpdateThumbnailProperties(IntPtr thumb, ref ThumbProps p);
  [DllImport("dwmapi.dll")] static extern int DwmQueryThumbnailSourceSize(IntPtr thumb, out SZ size);
  [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h, int attr, ref int val, int size);
  [StructLayout(LayoutKind.Sequential)] struct PT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] struct SZ { public int W, H; }
  [StructLayout(LayoutKind.Sequential)] struct RC { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct ThumbProps {
    public int Flags; public RC Dest; public RC Src; public byte Opacity;
    [MarshalAs(UnmanagedType.Bool)] public bool Visible; [MarshalAs(UnmanagedType.Bool)] public bool ClientOnly;
  }
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int val, int size);
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(int access, bool inherit, int pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool QueryFullProcessImageName(IntPtr h, int flags, StringBuilder sb, ref int size);

  static readonly string Dir = Path.Combine(Environment.GetEnvironmentVariable("USERPROFILE"), @".glzr\zebar\regolith");
  static string WinFile { get { return Path.Combine(Dir, "windows.json"); } }
  static string IconFile { get { return Path.Combine(Dir, "icons.json"); } }

  // ---------------------------------------------------------------- comandos
  static IntPtr Parse(string s) { long n; return long.TryParse(s, out n) ? new IntPtr(n) : IntPtr.Zero; }

  [DllImport("user32.dll")] static extern void SwitchToThisWindow(IntPtr h, bool altTab);

  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr res);

  // minimizar: o mesmo comando do botão da janela (WM_SYSCOMMAND/SC_MINIMIZE). SW_MINIMIZE é ignorado por apps como o Gerenciador
  // de Tarefas; se falhar (janela elevada), tenta SW_SHOWMINIMIZED e por fim Win+Seta para baixo.
  static void Minimize(IntPtr h) {
    IntPtr r;
    SendMessageTimeout(h, 0x112, new IntPtr(0xF020), IntPtr.Zero, 2, 400, out r);
    if (IsIconic(h)) return;
    ShowWindow(h, 2);
    Thread.Sleep(60);
    for (int i = 0; i < 2 && !IsIconic(h); i++) {
      keybd_event(0x5B, 0, 0, 0); keybd_event(0x28, 0, 1, 0); keybd_event(0x28, 0, 3, 0); keybd_event(0x5B, 0, 2, 0);
      Thread.Sleep(160);
    }
  }

  // diagnóstico: com o arquivo taskd-debug.on na pasta ~\.config\regolith, cada clique grava o resultado em taskd-debug.on.log
  static void Dbg(string m) {
    try {
      string f = Path.Combine(Environment.GetEnvironmentVariable("USERPROFILE"), @".config\regolith\taskd-debug.on");
      if (File.Exists(f)) File.AppendAllText(f + ".log", DateTime.Now.ToString("HH:mm:ss.fff") + " " + m + "\r\n");
    } catch { }
  }

  static void Focus(IntPtr h) {
    if (h == IntPtr.Zero || !IsWindow(h)) return;
    bool iconic = IsIconic(h);
    Dbg("focus " + h.ToInt64() + " " + Txt(h) + " iconic=" + iconic + " fg=" + (GetForegroundWindow() == h));
    try { FocusInner(h, iconic); } finally { Dbg("  -> depois: iconic=" + IsIconic(h) + " fg=" + (GetForegroundWindow() == h)); }
  }

  static void FocusInner(IntPtr h, bool iconic) {
    if (!iconic && GetForegroundWindow() == h) { Minimize(h); return; }          // já na frente: minimiza (igual à barra nativa)
    if (iconic) {
      ShowWindow(h, 9);                                                           // restaura
      Thread.Sleep(40);
      if (IsIconic(h)) SwitchToThisWindow(h, true);                               // janela elevada: o ShowWindow é barrado, o SwitchToThisWindow não
    }
    // o Windows só deixa trocar o foco se houver uma tecla "em uso": o ALT solto resolve
    keybd_event(0x12, 0, 0, 0); keybd_event(0x12, 0, 2, 0);
    int pid; int fgThread = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
    int me = GetCurrentThreadId();
    if (fgThread != 0 && fgThread != me) AttachThreadInput(me, fgThread, true);
    SetForegroundWindow(h);
    if (fgThread != 0 && fgThread != me) AttachThreadInput(me, fgThread, false);
    if (GetForegroundWindow() != h) SwitchToThisWindow(h, true);
  }

  // ---------------------------------------------------------------- janelas
  class Win {
    public IntPtr H; public string Title, Class, Exe, Name; public int Pid;
    public bool Op;
  }
  class Item {
    public string Key, Name, Icon; public List<Win> Wins = new List<Win>(); public bool Active, Attn; public IntPtr Target;
  }

  static string Cls(IntPtr h) { var sb = new StringBuilder(128); GetClassName(h, sb, 128); return sb.ToString(); }
  static string Txt(IntPtr h) { var sb = new StringBuilder(512); GetWindowText(h, sb, 512); return sb.ToString(); }
  static string ImagePath(int pid) {
    IntPtr h = OpenProcess(0x1000, false, pid);
    if (h == IntPtr.Zero) return null;
    try { var sb = new StringBuilder(1024); int n = sb.Capacity; return QueryFullProcessImageName(h, 0, sb, ref n) ? sb.ToString() : null; }
    finally { CloseHandle(h); }
  }

  // janelas de apps modernos (UWP) são "ApplicationFrameWindow": o processo de verdade fica numa janela filha
  static int RealPid(IntPtr h, int pid) {
    int found = pid;
    EnumChildWindows(h, delegate(IntPtr c, IntPtr l) {
      int cp; GetWindowThreadProcessId(c, out cp);
      if (cp != pid && cp != 0) { found = cp; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }

  static readonly HashSet<string> SkipClass = new HashSet<string>(new[] {
    "Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow",
    "TopLevelWindowForOverflowXamlIsland", "NotifyIconOverflowWindow" });
  static readonly HashSet<string> SkipExe = new HashSet<string>(new[] { "zebar", "msedgewebview2" });

  static List<Win> Enumerate() {
    var list = new List<Win>();
    int self = Process.GetCurrentProcess().Id;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (!IsWindowVisible(h)) return true;
      string cls = Cls(h);
      string title = Txt(h);
      if (cls == "OperationStatusWindow") {            // diálogo de cópia/movimentação do Explorer
        list.Add(new Win { H = h, Title = title, Class = cls, Op = true });
        return true;
      }
      if (title.Length == 0 || SkipClass.Contains(cls)) return true;
      int ex = GetWindowLong(h, -20);
      bool tool = (ex & 0x80) != 0, appw = (ex & 0x40000) != 0;
      if (tool && !appw) return true;
      if (GetWindow(h, 4) != IntPtr.Zero && !appw) return true;   // tem dono (diálogo filho)
      int cloaked; DwmGetWindowAttribute(h, 14, out cloaked, 4);
      if (cloaked != 0) return true;                               // outra área de trabalho, ou app suspenso
      int pid; GetWindowThreadProcessId(h, out pid);
      if (pid == self) return true;
      if (cls == "ApplicationFrameWindow") pid = RealPid(h, pid);
      string path = ImagePath(pid);
      if (path == null) return true;
      string name = Path.GetFileNameWithoutExtension(path);
      if (SkipExe.Contains(name.ToLowerInvariant())) return true;
      list.Add(new Win { H = h, Title = title, Class = cls, Exe = path, Name = name, Pid = pid });
      return true;
    }, IntPtr.Zero);
    return list;
  }

  // ---------------------------------------------------------------- ícones
  static readonly Dictionary<string, string> Icons = new Dictionary<string, string>();   // chave -> data URL
  static bool iconsDirty = false;
  static readonly Dictionary<string, Bitmap> IconBmp = new Dictionary<string, Bitmap>();
  static string IconKey(string path) {
    string k = path.ToLowerInvariant();
    if (Icons.ContainsKey(k)) return k;
    string url = "";
    try {
      using (Icon ic = Icon.ExtractAssociatedIcon(path))
      using (Bitmap bmp = ic.ToBitmap())
      using (var ms = new MemoryStream()) {
        bmp.Save(ms, ImageFormat.Png);
        url = "data:image/png;base64," + Convert.ToBase64String(ms.ToArray());
        IconBmp[k] = new Bitmap(bmp);
      }
    } catch { }
    Icons[k] = url; iconsDirty = true;
    return k;
  }

  // ---------------------------------------------------------------- cópia/movimentação (UI Automation)
  class OpInfo { public int Pct = -1; public string Label = "", Speed = "", Eta = "", Left = ""; public bool Paused; }
  static readonly Dictionary<long, List<OpInfo>> opCache = new Dictionary<long, List<OpInfo>>();
  static readonly Dictionary<long, DateTime> opAt = new Dictionary<long, DateTime>();
  static readonly Regex PctRe = new Regex(@"(\d{1,3})\s*%");
  static readonly Regex TailPct = new Regex(@"\s*[-–]\s*(?:[^-–]*-\s*)?\d{1,3}\s*%[^-–]*$");

  // O Windows 11 junta todas as operações numa janela só, com um "bloco" (OperationTileDialog) por operação.
  // Cada bloco tem o nome "Copiando N itens de A para B - 67% concluído" e um gráfico com "Velocidade: 15,8 MB por segundo".
  // A UI Automation só carrega quando existe uma operação em andamento (método separado = assembly carregado sob demanda).
  [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
  static List<OpInfo> ReadTiles(IntPtr h) {
    var res = new List<OpInfo>();
    AutomationElement root = AutomationElement.FromHandle(h);
    var tiles = root.FindAll(TreeScope.Children | TreeScope.Descendants, new PropertyCondition(AutomationElement.ClassNameProperty, "OperationTileDialog"));
    foreach (AutomationElement t in tiles) {
      var op = new OpInfo();
      string name = t.Current.Name ?? "";
      Match m = PctRe.Match(name.Substring(Math.Max(0, name.Length - 40)));
      if (m.Success) op.Pct = Math.Min(100, int.Parse(m.Groups[1].Value));
      op.Paused = name.IndexOf("paus", StringComparison.OrdinalIgnoreCase) >= 0;
      op.Label = TailPct.Replace(name, "").Trim();
      var kids = t.FindAll(TreeScope.Descendants, Condition.TrueCondition);
      string prev = "";
      foreach (AutomationElement e in kids) {
        string n = e.Current.Name ?? "", cls = e.Current.ClassName ?? "";
        if (cls == "ChartView") {
          int i = n.IndexOf("Velocidade:", StringComparison.OrdinalIgnoreCase);
          if (i < 0) i = n.IndexOf("Speed:", StringComparison.OrdinalIgnoreCase);
          if (i >= 0) op.Speed = n.Substring(n.IndexOf(':', i) + 1).Trim();
        } else if (cls == "Element" && n.Length > 0) {
          string p = prev.ToLowerInvariant();
          if (p.StartsWith("tempo restante") || p.StartsWith("time remaining")) op.Eta = n.Trim();
          else if (p.StartsWith("itens restantes") || p.StartsWith("items remaining")) op.Left = n.Trim();
          prev = n;
        }
      }
      res.Add(op);
    }
    return res;
  }

  static List<OpInfo> ReadOp(Win w) {
    long key = w.H.ToInt64();
    DateTime last; List<OpInfo> cached;
    if (opAt.TryGetValue(key, out last) && opCache.TryGetValue(key, out cached) && (DateTime.UtcNow - last).TotalMilliseconds < 1000) return cached;
    var list = new List<OpInfo>();
    try { list = ReadTiles(w.H); } catch { }
    if (list.Count == 0) {                                         // sem blocos legíveis: usa só o título ("7% concluído")
      var op = new OpInfo(); Match m = PctRe.Match(w.Title);
      if (m.Success) op.Pct = Math.Min(100, int.Parse(m.Groups[1].Value));
      op.Label = w.Title; list.Add(op);
    }
    opCache[key] = list; opAt[key] = DateTime.UtcNow;
    return list;
  }

  // ---------------------------------------------------------------- estado e JSON
  static readonly List<string> Order = new List<string>();     // ordem de aparição dos apps (não embaralha ao trocar de foco)
  static readonly HashSet<long> Attention = new HashSet<long>();
  static string lastJson = "";
  static readonly object Lock = new object();

  static string J(string s) {
    var sb = new StringBuilder("\"");
    foreach (char c in s ?? "") {
      if (c == '"') sb.Append("\\\""); else if (c == '\\') sb.Append("\\\\");
      else if (c < 32) sb.Append(' '); else sb.Append(c);
    }
    return sb.Append('"').ToString();
  }

  static void WriteAtomic(string path, string text) {
    string tmp = path + ".tmp";
    File.WriteAllText(tmp, text, new UTF8Encoding(false));
    if (File.Exists(path)) File.Delete(path);
    File.Move(tmp, path);
  }

  static void Refresh() {
    lock (Lock) {
      try {
        var wins = Enumerate();
        IntPtr fg = GetForegroundWindow();
        var items = new Dictionary<string, Item>();
        var ops = new List<Win>();
        foreach (Win w in wins) {
          if (w.Op) { ops.Add(w); continue; }
          string key = IconKey(w.Exe);
          Item it;
          if (!items.TryGetValue(key, out it)) { it = new Item { Key = key, Name = w.Name, Icon = key }; items[key] = it; }
          it.Wins.Add(w);                                  // EnumWindows vem na ordem de empilhamento: a primeira é a mais recente
          if (w.H == fg) { it.Active = true; Attention.Remove(w.H.ToInt64()); }
          if (Attention.Contains(w.H.ToInt64())) it.Attn = true;
        }
        foreach (string k in new List<string>(Order)) if (!items.ContainsKey(k)) Order.Remove(k);
        foreach (string k in items.Keys) if (!Order.Contains(k)) Order.Add(k);

        var view = new List<string>(PinKeys);                      // fixados primeiro (na ordem em que foram fixados)
        foreach (string k in Order) if (!PinPath.ContainsKey(k)) view.Add(k);
        var sb = new StringBuilder("{\"fg\":" + fg.ToInt64() + ",\"items\":[");
        bool first = true;
        foreach (string k in view) {
          Item it;
          if (!items.TryGetValue(k, out it)) {                     // fixado, mas fechado
            string pth = PinPath[k];
            IconKey(pth);
            if (!first) sb.Append(','); first = false;
            sb.Append("{\"key\":" + J(k) + ",\"name\":" + J(Path.GetFileNameWithoutExtension(pth)) + ",\"count\":0,\"target\":0,\"active\":false,\"attn\":false,\"hwnds\":[],\"titles\":[],\"pinned\":true,\"running\":false}");
            continue;
          }
          // alvo do clique: a janela mais recente; se o app já está na frente e tem mais de uma, a próxima
          it.Target = it.Wins[0].H;
          if (it.Active && it.Wins.Count > 1) { it.Target = it.Wins[0].H == fg ? it.Wins[1].H : it.Wins[0].H; }
          if (!first) sb.Append(','); first = false;
          sb.Append("{\"key\":" + J(it.Key) + ",\"name\":" + J(it.Name) + ",\"count\":" + it.Wins.Count + ",\"target\":" + it.Target.ToInt64() +
                    ",\"active\":" + (it.Active ? "true" : "false") + ",\"attn\":" + (it.Attn ? "true" : "false") + ",\"hwnds\":[");
          for (int i = 0; i < it.Wins.Count && i < 5; i++) { if (i > 0) sb.Append(','); sb.Append(it.Wins[i].H.ToInt64()); }
          sb.Append("],\"titles\":[");
          for (int i = 0; i < it.Wins.Count && i < 8; i++) { if (i > 0) sb.Append(','); sb.Append(J(it.Wins[i].Title)); }
          sb.Append("],\"pinned\":" + (PinPath.ContainsKey(k) ? "true" : "false") + ",\"running\":true}");
        }
        sb.Append("],\"ops\":[");
        var seen = new HashSet<long>();
        first = true;
        foreach (Win w in ops) {
          seen.Add(w.H.ToInt64());
          foreach (OpInfo op in ReadOp(w)) {
            if (!first) sb.Append(','); first = false;
            sb.Append("{\"hwnd\":" + w.H.ToInt64() + ",\"pct\":" + op.Pct + ",\"paused\":" + (op.Paused ? "true" : "false") +
                      ",\"label\":" + J(op.Label) + ",\"speed\":" + J(op.Speed) + ",\"eta\":" + J(op.Eta) + ",\"left\":" + J(op.Left) + "}");
          }
        }
        sb.Append("]}");
        foreach (long k in new List<long>(opCache.Keys)) if (!seen.Contains(k)) { opCache.Remove(k); opAt.Remove(k); }

        if (iconsDirty) {
          var ib = new StringBuilder("{"); bool f = true;
          foreach (var kv in Icons) { if (!f) ib.Append(','); f = false; ib.Append(J(kv.Key) + ":" + J(kv.Value)); }
          WriteAtomic(IconFile, ib.Append('}').ToString());
          iconsDirty = false;
        }
        string json = sb.ToString();
        if (json != lastJson) {
          lastJson = json; WriteAtomic(WinFile, json);
          var sum = new StringBuilder();
          foreach (string k in Order) { Item it = items[k]; sum.Append(it.Name + ":" + it.Wins.Count + (it.Active ? "*" : "") + (it.Attn ? "!" : "") + (IsIconic(it.Wins[0].H) ? "_" : "") + " "); }
          Dbg("lista " + sum);
        }
      } catch (Exception ex) {
        try { File.AppendAllText(Path.Combine(Path.GetDirectoryName(Dir), "taskd-error.log"), DateTime.Now + " " + ex + "\r\n"); } catch { }
      }
    }
  }

  // ---------------------------------------------------------------- sidebar não ativável
  // Clicar na sidebar ativava a janela do Zebar, que segurava o foco ~1,5 s e depois o devolvia ao app anterior:
  // o app que o clique trouxe para a frente voltava para trás (e o 1º clique era "engolido"). Com WS_EX_NOACTIVATE
  // o clique chega normalmente, mas a janela nunca rouba o foco (como a barra de tarefas nativa).
  static long sidebarDone = 0;
  static void MakeSidebarNoActivate() {
    int total = 0;
    var zp = new HashSet<int>();
    foreach (Process p in Process.GetProcessesByName("zebar")) zp.Add(p.Id);
    if (zp.Count == 0) return;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      int pid; GetWindowThreadProcessId(h, out pid);
      if (!zp.Contains(pid) || !IsWindowVisible(h)) return true;
      RC r; GetWindowRect(h, out r);
      int w = r.R - r.L;
      if (r.L == 0 && r.T == 0 && w > 20 && w < 140 && r.B - r.T > 400) {          // a sidebar: colada à esquerda, estreita e alta
        int ex = GetWindowLong(h, -20);
        if ((ex & 0x08000000) == 0) { SetWindowLong(h, -20, ex | 0x08000000); Dbg("sidebar: WS_EX_NOACTIVATE aplicado em " + h.ToInt64()); }
      }
      return true;
    }, IntPtr.Zero);
  }

  // ---------------------------------------------------------------- hook do shell (janela criada/fechada/piscando)
  class ShellHook : NativeWindow {
    uint msg = RegisterWindowMessage("SHELLHOOK");
    public ShellHook() { CreateHandle(new CreateParams()); RegisterShellHookWindow(Handle); }
    protected override void WndProc(ref Message m) {
      if (m.Msg == msg) {
        int raw = m.WParam.ToInt32(), code = raw & 0x7FFF;
        long h = m.LParam.ToInt64();
        if (code == 0x06 && (raw & 0x8000) != 0) Attention.Add(h);            // HSHELL_FLASH (só com o bit alto; sem ele é REDRAW, título mudou)
        else if (code == 0x04 || code == 0x08) Attention.Remove(h);           // ativada: some o aviso
        else if (code == 0x02) Attention.Remove(h);                           // destruída
        if (code == 1 || code == 2 || code == 4 || code == 6 || code == 0x0C) Refresh();
      }
      base.WndProc(ref m);
    }
    public void Stop() { DeregisterShellHookWindow(Handle); DestroyHandle(); }
  }

  // ---------------------------------------------------------------- apps fixados
  static readonly List<string> PinKeys = new List<string>();                      // chave = caminho do .exe em minúsculas
  static readonly Dictionary<string, string> PinPath = new Dictionary<string, string>();
  static string PinFile { get { return Path.Combine(Environment.GetEnvironmentVariable("USERPROFILE"), @".config\regolith\pinned.json"); } }
  static void LoadPins() {
    try {
      if (!File.Exists(PinFile)) return;
      foreach (Match m in Regex.Matches(File.ReadAllText(PinFile), "\"((?:[^\"\\\\]|\\\\.)*)\"")) {
        string p = Regex.Unescape(m.Groups[1].Value), k = p.ToLowerInvariant();
        if (!PinPath.ContainsKey(k)) { PinKeys.Add(k); PinPath[k] = p; }
      }
    } catch { }
  }
  static void SavePins() {
    try {
      var sb = new StringBuilder("[");
      for (int i = 0; i < PinKeys.Count; i++) { if (i > 0) sb.Append(",\r\n "); sb.Append(J(PinPath[PinKeys[i]])); }
      File.WriteAllText(PinFile, sb.Append("]").ToString(), new UTF8Encoding(false));
    } catch { }
  }
  static string PathOfWindow(IntPtr h) {
    if (!IsWindow(h)) return null;
    int pid; GetWindowThreadProcessId(h, out pid);
    return ImagePath(Cls(h) == "ApplicationFrameWindow" ? RealPid(h, pid) : pid);
  }
  static void Pin(string path) {
    string k = path.ToLowerInvariant();
    if (PinPath.ContainsKey(k)) return;
    PinKeys.Add(k); PinPath[k] = path; SavePins(); lastJson = ""; Refresh();
  }
  static void Unpin(string k) {
    if (!PinPath.ContainsKey(k)) return;
    PinPath.Remove(k); PinKeys.Remove(k); SavePins(); lastJson = ""; Refresh();
  }
  static void Launch(string k) {
    string p;
    if (!PinPath.TryGetValue(k, out p) || !File.Exists(p)) return;                 // só abre o que está na lista de fixados
    try { Process.Start(new ProcessStartInfo(p) { UseShellExecute = true, WorkingDirectory = Path.GetDirectoryName(p) }); } catch { }
  }

  // tema compartilhado (theme.css do regolith)
  static class Th {
    static readonly Dictionary<string, Color> d = new Dictionary<string, Color>();
    static readonly Regex Var = new Regex(@"--([a-z0-9-]+)\s*:\s*#([0-9a-fA-F]{6})");
    public static void Load() {
      d.Clear();
      try { foreach (Match m in Var.Matches(File.ReadAllText(Path.Combine(Dir, "theme.css")))) d[m.Groups[1].Value] = ColorTranslator.FromHtml("#" + m.Groups[2].Value); } catch { }
    }
    public static Color C(string n, Color def) { Color c; return d.TryGetValue(n, out c) ? c : def; }
  }

  // menu de contexto (botão direito no ícone): janelinha nativa sem foco, no tema
  class MenuForm : Form {
    readonly List<string> labels = new List<string>();
    readonly List<Action> acts = new List<Action>();
    int hot = -1, sidebarW, rowH, pad; float sc = 1f;
    readonly System.Windows.Forms.Timer watch = new System.Windows.Forms.Timer { Interval = 100 };
    DateTime outSince = DateTime.MinValue;
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams { get { var cp = base.CreateParams; cp.ExStyle |= 0x08000000 | 0x80 | 0x8; return cp; } }
    public MenuForm() {
      FormBorderStyle = FormBorderStyle.None; ShowInTaskbar = false; StartPosition = FormStartPosition.Manual;
      TopMost = true; DoubleBuffered = true; Font = new Font("Segoe UI", 9.5f);
      using (Graphics g = CreateGraphics()) sc = g.DpiX / 96f;
      watch.Tick += delegate { Watch(); };
      var h = Handle; int round = 2; DwmSetWindowAttribute(h, 33, ref round, 4);
    }
    public void ShowFor(int y, int xRight, List<KeyValuePair<string, Action>> items) {
      Th.Load(); labels.Clear(); acts.Clear();
      int wmax = 0;
      foreach (var it in items) { labels.Add(it.Key); acts.Add(it.Value); wmax = Math.Max(wmax, TextRenderer.MeasureText(it.Key, Font).Width); }
      sidebarW = xRight; hot = -1; rowH = (int)(30 * sc); pad = (int)(6 * sc);
      int W = Math.Max((int)(170 * sc), wmax + (int)(36 * sc)), H = labels.Count * rowH + 2 * pad;
      Rectangle scr = Screen.PrimaryScreen.Bounds;
      SetBounds(xRight + pad, Math.Max(pad, Math.Min(y - H / 2, scr.Bottom - H - pad)), W, H);
      if (!Visible) Show();
      outSince = DateTime.MinValue; watch.Start(); Invalidate();
    }
    public void HideNow() { watch.Stop(); if (Visible) Hide(); }
    void Watch() {
      PT p; GetCursorPos(out p);
      bool inForm = Bounds.Contains(p.X, p.Y);
      if ((GetAsyncKeyState(0x01) & 0x8000) != 0 && !inForm) { HideNow(); return; }       // clique fora
      if ((GetAsyncKeyState(0x1B) & 0x8000) != 0) { HideNow(); return; }                  // Esc
      if (inForm || p.X < sidebarW) { outSince = DateTime.MinValue; return; }
      if (outSince == DateTime.MinValue) outSince = DateTime.UtcNow;
      else if ((DateTime.UtcNow - outSince).TotalMilliseconds > 2500) HideNow();
    }
    protected override void OnPaint(PaintEventArgs e) {
      Graphics g = e.Graphics;
      g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
      g.Clear(Th.C("bg-alt", Color.FromArgb(0x30, 0x30, 0x30)));
      using (var pen = new Pen(Th.C("line", Color.Gray))) g.DrawRectangle(pen, 0, 0, Width - 1, Height - 1);
      var sf = new StringFormat { LineAlignment = StringAlignment.Center, FormatFlags = StringFormatFlags.NoWrap };
      for (int i = 0; i < labels.Count; i++) {
        var r = new Rectangle(pad / 2, pad + i * rowH, Width - pad, rowH);
        if (i == hot) using (var b = new SolidBrush(Th.C("sel", Color.DimGray))) g.FillRectangle(b, r);
        using (var b = new SolidBrush(labels[i].StartsWith("Fechar") ? Th.C("red", Color.Red) : Th.C("fg", Color.White)))
          g.DrawString(labels[i], Font, b, new RectangleF(r.X + 10 * sc, r.Y, r.Width - 12 * sc, r.Height), sf);
      }
    }
    int Hit(Point p) { int i = (p.Y - pad) / rowH; return (p.Y >= pad && i >= 0 && i < labels.Count) ? i : -1; }
    protected override void OnMouseMove(MouseEventArgs e) { int i = Hit(e.Location); if (i != hot) { hot = i; Invalidate(); } }
    protected override void OnMouseLeave(EventArgs e) { hot = -1; Invalidate(); }
    protected override void OnMouseDown(MouseEventArgs e) {
      int i = Hit(e.Location);
      if (i < 0 || e.Button != MouseButtons.Left) return;
      Action a = acts[i];
      HideNow();
      a();
    }
  }
  static MenuForm mf;

  static void ShowMenu(int y, int x, string k, IntPtr w) {
    pv.HideNow();
    bool pinned = PinPath.ContainsKey(k), running = IsWindow(w);
    var items = new List<KeyValuePair<string, Action>>();
    if (!running) items.Add(new KeyValuePair<string, Action>("Abrir", delegate { Launch(k); }));
    if (pinned) items.Add(new KeyValuePair<string, Action>("Desafixar da barra", delegate { Unpin(k); }));
    else if (running) items.Add(new KeyValuePair<string, Action>("Fixar na barra", delegate { string p = PathOfWindow(w); if (p != null) Pin(p); }));
    if (running) items.Add(new KeyValuePair<string, Action>("Fechar janela", delegate { PostMessage(w, 0x10, IntPtr.Zero, IntPtr.Zero); }));
    if (items.Count > 0) mf.ShowFor(y, x, items);
  }

  // ---------------------------------------------------------------- miniaturas ao passar o mouse (igual ao Windows)
  // Janelinha nativa (sem foco) com miniaturas ao vivo do DWM: não usa navegador, então quase não gasta RAM.
  // As cores vêm do theme.css do regolith, relido a cada vez que aparece.
  class Card { public IntPtr Win; public string Title, Key; public IntPtr Thumb; public Rectangle Box, Area, Close; public bool NoThumb; }

  class PreviewForm : Form {
    readonly List<Card> cards = new List<Card>();
    readonly Dictionary<string, Color> th = new Dictionary<string, Color>();
    int hot = -1; bool hotClose; int cursorY, sidebarW; float sc = 1f;
    readonly System.Windows.Forms.Timer watch = new System.Windows.Forms.Timer { Interval = 100 };
    DateTime outSince = DateTime.MinValue;
    static readonly Regex Var = new Regex(@"--([a-z0-9-]+)\s*:\s*#([0-9a-fA-F]{6})");

    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams { get { var cp = base.CreateParams; cp.ExStyle |= 0x08000000 | 0x80 | 0x8; return cp; } }

    public PreviewForm() {
      FormBorderStyle = FormBorderStyle.None; ShowInTaskbar = false; StartPosition = FormStartPosition.Manual;
      TopMost = true; DoubleBuffered = true; Font = new Font("Segoe UI", 9f);
      using (Graphics g = CreateGraphics()) sc = g.DpiX / 96f;
      watch.Tick += delegate { Watch(); };
      var h = Handle;                                    // cria o handle sem mostrar (o pipe usa BeginInvoke)
      int round = 2; DwmSetWindowAttribute(h, 33, ref round, 4);
    }

    Color C(string name, Color def) { Color c; return th.TryGetValue(name, out c) ? c : def; }
    void LoadTheme() {
      th.Clear();
      try {
        foreach (Match m in Var.Matches(File.ReadAllText(Path.Combine(Dir, "theme.css"))))
          th[m.Groups[1].Value] = ColorTranslator.FromHtml("#" + m.Groups[2].Value);
      } catch { }
    }

    public void ShowFor(int y, int xRight, List<IntPtr> wins) {
      LoadTheme();
      ClearThumbs(); cards.Clear();
      foreach (IntPtr w in wins) {
        if (!IsWindow(w) || cards.Count >= 5) continue;
        int pid; GetWindowThreadProcessId(w, out pid);
        string path = Cls(w) == "ApplicationFrameWindow" ? ImagePath(RealPid(w, pid)) : ImagePath(pid);
        cards.Add(new Card { Win = w, Title = Txt(w), Key = path == null ? "" : path.ToLowerInvariant() });
      }
      if (cards.Count == 0) { HideNow(); return; }
      cursorY = y; sidebarW = xRight; hot = -1;
      Relayout();
      if (!Visible) Show();
      watch.Start(); outSince = DateTime.MinValue;
    }

    void ClearThumbs() { foreach (Card c in cards) if (c.Thumb != IntPtr.Zero) { DwmUnregisterThumbnail(c.Thumb); c.Thumb = IntPtr.Zero; } }

    void Relayout() {
      ClearThumbs();
      int pad = (int)(8 * sc), gap = (int)(6 * sc), tw = (int)(220 * sc), thh = (int)(130 * sc), titleH = (int)(28 * sc);
      int cw = tw + 2 * pad, ch = titleH + thh + pad;
      int W = cards.Count * cw + (cards.Count + 1) * gap, H = ch + 2 * gap;
      Rectangle scr = Screen.PrimaryScreen.Bounds;
      int left = sidebarW + gap, top = Math.Max(gap, Math.Min(cursorY - H / 2, scr.Bottom - H - gap));
      SetBounds(left, top, W, H);
      for (int i = 0; i < cards.Count; i++) {
        Card c = cards[i];
        c.Box = new Rectangle(gap + i * (cw + gap), gap, cw, ch);
        c.Area = new Rectangle(c.Box.X + pad, c.Box.Y + titleH, tw, thh);
        int cb = (int)(22 * sc);
        c.Close = new Rectangle(c.Box.Right - pad - cb, c.Box.Y + (titleH - cb) / 2, cb, cb);
        c.NoThumb = true;
        IntPtr t;
        if (!IsIconic(c.Win) && Handle != IntPtr.Zero && DwmRegisterThumbnail(Handle, c.Win, out t) == 0) {
          SZ sz; DwmQueryThumbnailSourceSize(t, out sz);
          if (sz.W > 0 && sz.H > 0) {
            double k = Math.Min((double)tw / sz.W, (double)thh / sz.H);
            int dw = Math.Max(1, (int)(sz.W * k)), dh = Math.Max(1, (int)(sz.H * k));
            var p = new ThumbProps { Flags = 1 | 4 | 8 | 16, Opacity = 255, Visible = true, ClientOnly = false };
            p.Dest = new RC { L = c.Area.X + (tw - dw) / 2, T = c.Area.Y + (thh - dh) / 2, R = c.Area.X + (tw + dw) / 2, B = c.Area.Y + (thh + dh) / 2 };
            DwmUpdateThumbnailProperties(t, ref p);
            c.Thumb = t; c.NoThumb = false;
          } else DwmUnregisterThumbnail(t);
        }
      }
      Invalidate();
    }

    public void HideNow() { watch.Stop(); ClearThumbs(); cards.Clear(); if (Visible) Hide(); }

    void Watch() {
      PT p; GetCursorPos(out p);
      bool inForm = Bounds.Contains(p.X, p.Y);
      bool inSide = p.X < sidebarW;
      bool changed = false;
      for (int i = cards.Count - 1; i >= 0; i--) if (!IsWindow(cards[i].Win)) { cards.RemoveAt(i); changed = true; }
      if (cards.Count == 0) { HideNow(); return; }
      foreach (Card c in cards) { string t = Txt(c.Win); if (t != c.Title) { c.Title = t; changed = true; } }
      if (changed) Relayout();
      if (inSide && (GetAsyncKeyState(0x01) & 0x8000) != 0) { HideNow(); return; }       // clicou na barra: some
      if (inForm || inSide) { outSince = DateTime.MinValue; return; }
      if (outSince == DateTime.MinValue) outSince = DateTime.UtcNow;
      else if ((DateTime.UtcNow - outSince).TotalMilliseconds > 250) HideNow();
    }

    protected override void OnPaint(PaintEventArgs e) {
      Graphics g = e.Graphics;
      g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
      g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
      g.Clear(C("bg-alt", Color.FromArgb(0x30, 0x30, 0x30)));
      using (var pen = new Pen(C("line", Color.Gray))) g.DrawRectangle(pen, 0, 0, Width - 1, Height - 1);
      Color fg = C("fg", Color.White), sub = C("subtle", Color.Silver);
      var sf = new StringFormat { Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap, LineAlignment = StringAlignment.Center };
      int ic = (int)(16 * sc);
      for (int i = 0; i < cards.Count; i++) {
        Card c = cards[i];
        if (i == hot) using (var b = new SolidBrush(C("sel", Color.DimGray))) g.FillRectangle(b, c.Box);
        using (var b = new SolidBrush(C("bg-deep", Color.Black))) g.FillRectangle(b, c.Area);
        Bitmap bmp; IconBmp.TryGetValue(c.Key, out bmp);
        int titleH = c.Area.Y - c.Box.Y;
        if (bmp != null) g.DrawImage(bmp, c.Box.X + (int)(8 * sc), c.Box.Y + (titleH - ic) / 2, ic, ic);
        int tx = c.Box.X + (int)(8 * sc) + ic + (int)(6 * sc);
        using (var b = new SolidBrush(fg))
          g.DrawString(c.Title, Font, b, new RectangleF(tx, c.Box.Y, c.Close.X - tx - 2, titleH), sf);
        if (i == hot) {
          if (hotClose) using (var b = new SolidBrush(C("red", Color.Red))) g.FillRectangle(b, c.Close);
          using (var b = new SolidBrush(hotClose ? C("bg-deep", Color.Black) : sub)) {
            var cf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
            g.DrawString("\u2715", Font, b, c.Close, cf);
          }
        }
        if (c.NoThumb && bmp != null) {
          int big = (int)(32 * sc);
          g.DrawImage(bmp, c.Area.X + (c.Area.Width - big) / 2, c.Area.Y + (c.Area.Height - big) / 2 - (int)(8 * sc), big, big);
          using (var b = new SolidBrush(sub)) g.DrawString("minimizada", Font, b, c.Area, new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Far });
        }
      }
    }

    int HitCard(Point p) { for (int i = 0; i < cards.Count; i++) if (cards[i].Box.Contains(p)) return i; return -1; }
    protected override void OnMouseMove(MouseEventArgs e) {
      int i = HitCard(e.Location);
      bool cl = i >= 0 && cards[i].Close.Contains(e.Location);
      if (i != hot || cl != hotClose) { hot = i; hotClose = cl; Invalidate(); }
    }
    protected override void OnMouseLeave(EventArgs e) { hot = -1; hotClose = false; Invalidate(); }
    protected override void OnMouseDown(MouseEventArgs e) {
      int i = HitCard(e.Location);
      if (i < 0) return;
      Card c = cards[i];
      if (e.Button == MouseButtons.Middle || (e.Button == MouseButtons.Left && c.Close.Contains(e.Location))) {
        PostMessage(c.Win, 0x10, IntPtr.Zero, IntPtr.Zero);
      } else if (e.Button == MouseButtons.Left) {
        HideNow(); TaskD.Focus(c.Win);
      }
    }
  }

  static PreviewForm pv;

  // pipe: os comandos curtos (-Preview / -Hide) chegam ao daemon por aqui
  static void PipeLoop() {
    while (true) {
      try {
        using (var ps = new NamedPipeServerStream("regolith-taskd", PipeDirection.In, 1)) {
          ps.WaitForConnection();
          using (var r = new StreamReader(ps)) {
            string line = r.ReadLine();
            if (line != null) pv.BeginInvoke(new Action(delegate { OnCommand(line); }));
          }
        }
      } catch { Thread.Sleep(200); }
    }
  }
  static void OnCommand(string line) {
    string[] a = line.Split(' ');
    if (a[0] == "H") pv.HideNow();
    else if (a[0] == "P" && a.Length >= 4) {
      int y, x; if (!int.TryParse(a[1], out y) || !int.TryParse(a[2], out x)) return;
      var wins = new List<IntPtr>();
      for (int i = 3; i < a.Length; i++) { IntPtr h = Parse(a[i]); if (h != IntPtr.Zero) wins.Add(h); }
      pv.ShowFor(y, x, wins);
    }
  }
  static void Send(string line) {
    try {
      using (var c = new NamedPipeClientStream(".", "regolith-taskd", PipeDirection.Out)) {
        c.Connect(300);
        var w = new StreamWriter(c); w.WriteLine(line); w.Flush();
      }
    } catch { }
  }

  // HTTP local (127.0.0.1): o Zebar chama o daemon por fetch(), sem abrir um processo por clique (era o atraso).
  // Só aceita quem sabe o token (taskd.json, na pasta do widget) e o Host certo, para outras páginas não mandarem fechar janelas.
  static int HttpPort = 0;                       // porta livre escolhida pelo sistema, publicada em taskd.json
  static string token = Guid.NewGuid().ToString("N");

  static void HttpLoop() {
    TcpListener l;
    try { l = new TcpListener(IPAddress.Loopback, 0); l.Start(); HttpPort = ((IPEndPoint)l.LocalEndpoint).Port; }
    catch (Exception ex) { try { File.AppendAllText(Path.Combine(Path.GetDirectoryName(Dir), "taskd-error.log"), DateTime.Now + " http: " + ex.Message + "\r\n"); } catch { } return; }
    try { WriteAtomic(Path.Combine(Dir, "taskd.json"), "{\"port\":" + HttpPort + ",\"token\":\"" + token + "\"}"); } catch { }
    while (true) {
      try { TcpClient c = l.AcceptTcpClient(); ThreadPool.QueueUserWorkItem(delegate { Serve(c); }); }
      catch { Thread.Sleep(200); }
    }
  }
  static void Serve(TcpClient c) {
    try {
      using (c) {
        c.ReceiveTimeout = 1500;
        var st = c.GetStream();
        var r = new StreamReader(st, Encoding.ASCII);
        string line = r.ReadLine(), host = null, hl;
        while ((hl = r.ReadLine()) != null && hl.Length > 0)
          if (hl.StartsWith("Host:", StringComparison.OrdinalIgnoreCase)) host = hl.Substring(5).Trim();
        byte[] ok = Encoding.ASCII.GetBytes("HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n");
        st.Write(ok, 0, ok.Length);
        if (line == null || host != "127.0.0.1:" + HttpPort) return;
        string[] parts = line.Split(' ');
        if (parts.Length < 2 || parts[0] != "GET") return;
        string path = parts[1], qs = "";
        int qi = path.IndexOf('?');
        if (qi >= 0) { qs = path.Substring(qi + 1); path = path.Substring(0, qi); }
        var q = new Dictionary<string, string>();
        foreach (string kv in qs.Split('&')) { int e = kv.IndexOf('='); if (e > 0) q[kv.Substring(0, e)] = kv.Substring(e + 1); }
        string t; if (!q.TryGetValue("t", out t) || t != token) return;
        pv.BeginInvoke(new Action(delegate { Dispatch(path.TrimStart('/'), q); }));
      }
    } catch { }
  }
  static void Dispatch(string cmd, Dictionary<string, string> q) {
    string v;
    try { string dbg = Path.Combine(Path.GetDirectoryName(Path.GetDirectoryName(Dir)), "..\\.config\\regolith\\taskd-debug.on"); if (File.Exists(dbg)) File.AppendAllText(dbg + ".log", DateTime.Now.ToString("HH:mm:ss.fff") + " http " + cmd + "\r\n"); } catch { }
    IntPtr h = q.TryGetValue("h", out v) ? Parse(v.Split(',')[0]) : IntPtr.Zero;
    if (cmd == "focus") Focus(h);
    else if (cmd == "close") { if (IsWindow(h)) PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
    else if (cmd == "min") { if (IsWindow(h)) Minimize(h); }
    else if (cmd == "hide") pv.HideNow();
    else if (cmd == "launch") { string k; if (q.TryGetValue("k", out k)) Launch(Uri.UnescapeDataString(k)); }
    else if (cmd == "menu") {
      string k, sy, sx; int y, x;
      if (q.TryGetValue("k", out k) && q.TryGetValue("y", out sy) && q.TryGetValue("x", out sx) && int.TryParse(sy, out y) && int.TryParse(sx, out x))
        ShowMenu(y, x, Uri.UnescapeDataString(k), h);
    }
    else if (cmd == "log") { string m; if (q.TryGetValue("m", out m)) Dbg("js " + Uri.UnescapeDataString(m)); }
    else if (cmd == "preview") {
      int y = 0, x = 0;
      string sy, sx, hs;
      if (!q.TryGetValue("y", out sy) || !q.TryGetValue("x", out sx) || !q.TryGetValue("h", out hs)) return;
      if (!int.TryParse(sy, out y) || !int.TryParse(sx, out x)) return;
      var wins = new List<IntPtr>();
      foreach (string w in hs.Split(',')) { IntPtr wh = Parse(w); if (wh != IntPtr.Zero) wins.Add(wh); }
      pv.ShowFor(y, x, wins);
    }
  }

  static void Main(string[] a) {
    if (a.Length >= 1 && a[0] == "-Hide") { Send("H"); return; }
    if (a.Length >= 4 && a[0] == "-Preview") { Send("P " + string.Join(" ", a, 1, a.Length - 1)); return; }
    if (a.Length >= 2) {
      IntPtr h = Parse(a[1]);
      if (a[0] == "-Focus") Focus(h);
      else if (a[0] == "-Close") { if (IsWindow(h)) PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
      else if (a[0] == "-Min") { if (IsWindow(h)) Minimize(h); }
      return;
    }
    bool created;
    var mutex = new Mutex(true, "regolith-taskd", out created);
    if (!created) return;

    SetProcessDPIAware();
    LoadPins();
    pv = new PreviewForm();
    mf = new MenuForm();
    var pipe = new Thread(PipeLoop) { IsBackground = true }; pipe.Start();
    var http = new Thread(HttpLoop) { IsBackground = true }; http.Start();
    new ShellHook();

    var timer = new System.Windows.Forms.Timer { Interval = 500 };
    int ticks = 0;
    timer.Tick += delegate {
      Refresh();
      if (ticks % 4 == 0) MakeSidebarNoActivate();                                                  // ~2 s (o Zebar pode reiniciar)
      if (++ticks % 20 == 0) { GC.Collect(); EmptyWorkingSet(Process.GetCurrentProcess().Handle); }   // devolve RAM ao Windows (~10 s)
    };
    timer.Start();
    Refresh();
    Application.Run();
    GC.KeepAlive(mutex);
  }
}
