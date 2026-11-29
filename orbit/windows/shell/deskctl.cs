// regolith (Windows): troca de área de trabalho virtual do Windows, usado pela sidebar.
// Compilado em deskctl.exe pelo start-shell.ps1 (csc do .NET Framework). Abre em milissegundos, ao contrário do PowerShell.
//   deskctl.exe -To 3    vai para a área 3
//   deskctl.exe -New     cria uma nova (e vai para ela)
//   deskctl.exe -Close   fecha a atual
// Equivale aos atalhos nativos Ctrl+Win+Seta, Ctrl+Win+D e Ctrl+Win+F4.
using System;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Win32;

static class DeskCtl {
  [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte sc, int flags, int extra);
  const string Key = @"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

  static int Current() {
    var ids = Registry.GetValue(Key, "VirtualDesktopIDs", null) as byte[];
    var cur = Registry.GetValue(Key, "CurrentVirtualDesktop", null) as byte[];
    if (ids == null || cur == null) return 1;
    for (int i = 0; i + 16 <= ids.Length; i += 16)
      if (ids.Skip(i).Take(16).SequenceEqual(cur)) return i / 16 + 1;
    return 1;
  }

  // Ctrl+Win+<vk>, `times` vezes
  static void Chord(byte vk, int times, bool extended) {
    int ext = extended ? 1 : 0;
    keybd_event(0xA2, 0, 0, 0);           // Ctrl
    keybd_event(0x5B, 0, 0, 0);           // Win
    for (int n = 0; n < times; n++) {
      keybd_event(vk, 0, ext, 0);
      keybd_event(vk, 0, ext | 2, 0);
      if (n < times - 1) Thread.Sleep(60);
    }
    keybd_event(0x5B, 0, 2, 0);
    keybd_event(0xA2, 0, 2, 0);
  }

  static void Main(string[] a) {
    if (a.Length == 0) return;
    if (a[0] == "-New") Chord(0x44, 1, false);             // D
    else if (a[0] == "-Close") Chord(0x73, 1, false);           // F4
    else if (a[0] == "-To" && a.Length > 1) {
      int to;
      if (!int.TryParse(a[1], out to)) return;
      int delta = to - Current();
      if (delta > 0) Chord(0x27, delta, true);                  // seta direita
      else if (delta < 0) Chord(0x25, -delta, true);            // seta esquerda
    }
  }
}
