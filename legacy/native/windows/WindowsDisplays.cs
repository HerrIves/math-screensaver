using Microsoft.Win32;
using Microsoft.Win32.SafeHandles;
using System.Runtime.InteropServices;
using System.Security;

internal static class WindowsDisplays {
    const uint Active=1,GetInterfaceName=1;
    static readonly IntPtr InvalidHandle=new(-1);

    [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]
    struct DisplayDevice {
        internal uint Size;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=32)] internal string Name;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=128)] internal string Description;
        internal uint Flags;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=128)] internal string Id;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=128)] internal string Key;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct DeviceInterface {
        internal uint Size;
        internal Guid Class;
        internal uint Flags;
        internal IntPtr Reserved;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct DeviceInfo {
        internal uint Size;
        internal Guid Class;
        internal uint Instance;
        internal IntPtr Reserved;
    }

    [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="EnumDisplayDevicesW")]
    [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool EnumDisplayDevices(string device,uint index,ref DisplayDevice result,uint flags);
    [DllImport("setupapi.dll",SetLastError=true)]
    static extern IntPtr SetupDiCreateDeviceInfoList(IntPtr classGuid,IntPtr parent);
    [DllImport("setupapi.dll",CharSet=CharSet.Unicode,SetLastError=true,EntryPoint="SetupDiOpenDeviceInterfaceW")]
    [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool SetupDiOpenDeviceInterface(IntPtr set,string path,uint flags,ref DeviceInterface result);
    [DllImport("setupapi.dll",CharSet=CharSet.Unicode,SetLastError=true,EntryPoint="SetupDiGetDeviceInterfaceDetailW")]
    [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool SetupDiGetDeviceInterfaceDetail(IntPtr set,ref DeviceInterface iface,IntPtr detail,uint size,out uint required,ref DeviceInfo info);
    [DllImport("setupapi.dll",SetLastError=true)]
    static extern IntPtr SetupDiOpenDevRegKey(IntPtr set,ref DeviceInfo info,uint scope,uint profile,uint keyType,uint access);
    [DllImport("setupapi.dll")]
    [return:MarshalAs(UnmanagedType.Bool)]
    static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);

    // GDI screen name -> the active monitor's registered SetupAPI interface.
    // Mirrored or multiple possible targets must not be assigned an arbitrary EDID.
    static string? ActiveMonitorInterface(string deviceName) {
        var ids=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        for(uint i=0;;i++) {
            var device=new DisplayDevice { Size=(uint)Marshal.SizeOf<DisplayDevice>() };
            if(!EnumDisplayDevices(deviceName,i,ref device,GetInterfaceName))break;
            if((device.Flags&Active)==0)continue;
            if(string.IsNullOrWhiteSpace(device.Id))return null;
            ids.Add(device.Id);
        }
        return ids.Count==1?ids.Single():null;
    }

    static PhysicalSize? PhysicalDimensions(string? monitorInterface) {
        if(monitorInterface is null)return null;
        var set=SetupDiCreateDeviceInfoList(IntPtr.Zero,IntPtr.Zero);
        if(set==InvalidHandle)return null;
        try {
            var iface=new DeviceInterface { Size=(uint)Marshal.SizeOf<DeviceInterface>() };
            if(!SetupDiOpenDeviceInterface(set,monitorInterface,0,ref iface))return null;
            var info=new DeviceInfo { Size=(uint)Marshal.SizeOf<DeviceInfo>() };
            SetupDiGetDeviceInterfaceDetail(set,ref iface,IntPtr.Zero,0,out uint required,ref info);
            if(required<8||required>65536)return null;
            var buffer=Marshal.AllocHGlobal((int)required);
            try {
                Marshal.WriteInt32(buffer,IntPtr.Size==8?8:6); // SP_DEVICE_INTERFACE_DETAIL_DATA_W cbSize
                if(!SetupDiGetDeviceInterfaceDetail(set,ref iface,buffer,required,out _,ref info))return null;
                // DICS_FLAG_GLOBAL / DIREG_DEV / KEY_READ; never modify the registry.
                var handle=SetupDiOpenDevRegKey(set,ref info,1,0,1,0x20019);
                if(handle==InvalidHandle)return null;
                using var safe=new SafeRegistryHandle(handle,true);
                using var key=RegistryKey.FromHandle(safe);
                return DisplaySelection.ReadEdid(key.GetValue("EDID") as byte[]);
            } finally { Marshal.FreeHGlobal(buffer); }
        } catch(Exception error) when(error is UnauthorizedAccessException or SecurityException or IOException or ArgumentException) {
            return null;
        } finally { SetupDiDestroyDeviceInfoList(set); }
    }

    internal static DisplayCandidate Largest() {
        var entries=Screen.AllScreens.Select(screen=>(Screen:screen,Interface:ActiveMonitorInterface(screen.DeviceName))).ToArray();
        var unique=DisplaySelection.UniqueInterfaces(entries.Select(x=>x.Interface));
        var displays=entries.Select(x=>new DisplayCandidate(x.Screen.DeviceName,x.Screen.Bounds,x.Screen.Primary,
            x.Interface is null||!unique.Contains(x.Interface)?null:PhysicalDimensions(x.Interface)));
        return DisplaySelection.Largest(displays);
    }
}
