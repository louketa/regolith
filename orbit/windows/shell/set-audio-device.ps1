# regolith (Windows): troca o dispositivo de saída de áudio padrão (usado pelo popup de volume da sidebar).
#   set-audio-device.ps1 -Id <id do endpoint>   define como padrão (console, multimídia e comunicações)
#   set-audio-device.ps1 -Current               imprime o id do padrão atual
# Usa a interface COM IPolicyConfig (não documentada, mas é o que as ferramentas de troca de áudio usam).
param([string]$Id, [switch]$Current)

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

[Guid("f8679f50-850a-41cf-9c72-430f290290c8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IPolicyConfig {
  int GetMixFormat([MarshalAs(UnmanagedType.LPWStr)] string d, IntPtr f);
  int GetDeviceFormat([MarshalAs(UnmanagedType.LPWStr)] string d, int def, IntPtr f);
  int ResetDeviceFormat([MarshalAs(UnmanagedType.LPWStr)] string d);
  int SetDeviceFormat([MarshalAs(UnmanagedType.LPWStr)] string d, IntPtr e, IntPtr m);
  int GetProcessingPeriod([MarshalAs(UnmanagedType.LPWStr)] string d, int def, IntPtr p1, IntPtr p2);
  int SetProcessingPeriod([MarshalAs(UnmanagedType.LPWStr)] string d, IntPtr p);
  int GetShareMode([MarshalAs(UnmanagedType.LPWStr)] string d, IntPtr m);
  int SetShareMode([MarshalAs(UnmanagedType.LPWStr)] string d, IntPtr m);
  int GetPropertyValue([MarshalAs(UnmanagedType.LPWStr)] string d, IntPtr k, IntPtr v);
  int SetPropertyValue([MarshalAs(UnmanagedType.LPWStr)] string d, IntPtr k, IntPtr v);
  int SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string d, int role);
  int SetEndpointVisibility([MarshalAs(UnmanagedType.LPWStr)] string d, int visible);
}
[ComImport, Guid("870af99c-171d-4f9e-af0d-e63df40c2bc9")] class PolicyConfigClient {}

[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
  int Activate(ref Guid iid, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o);
  int OpenPropertyStore(int access, out IntPtr store);
  int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
  int GetState(out int state);
}
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
  int EnumAudioEndpoints(int flow, int mask, out IntPtr devs);
  int GetDefaultAudioEndpoint(int flow, int role, out IMMDevice dev);
}
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumerator {}

public static class AudioSwitch {
  public static void Set(string id) {
    var p = (IPolicyConfig)new PolicyConfigClient();
    for (int role = 0; role < 3; role++) p.SetDefaultEndpoint(id, role);
  }
  public static string Current() {
    var e = (IMMDeviceEnumerator)new MMDeviceEnumerator();
    IMMDevice d; e.GetDefaultAudioEndpoint(0, 0, out d);
    string id; d.GetId(out id);
    return id;
  }
}
'@

if ($Current) { [AudioSwitch]::Current(); return }
if ($Id) { [AudioSwitch]::Set($Id) }
