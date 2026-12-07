using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public sealed class Proc
{
    public int Pid;
    public int Parent;
    public string Name;
    public long Created;
    public long Cycles;
    public long Ticks;
    public long Switches;
    public long PrivateWs;
    public long Ws;
    public long PrivateBytes;
    public int Handles;
    public int Threads;
    public Dictionary<long, long> ThreadSwitches = new Dictionary<long, long>();
}

public static class Probe
{
    [DllImport("ntdll.dll")]
    static extern int NtQuerySystemInformation(int infoClass, IntPtr buffer, int length, out int needed);

    [DllImport("user32.dll")]
    static extern uint GetGuiResources(IntPtr process, uint flags);

    [DllImport("kernel32.dll")]
    static extern IntPtr OpenProcess(uint access, bool inherit, int pid);

    [DllImport("kernel32.dll")]
    static extern bool CloseHandle(IntPtr handle);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string className, string title);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hwnd, int command);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);

    const int SystemProcessInformation = 5;
    const uint InfoLengthMismatch = 0xC0000004;

    public static void Front(IntPtr hwnd)
    {
        keybd_event(0x12, 0, 0, UIntPtr.Zero);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        ShowWindow(hwnd, 9);
        SetForegroundWindow(hwnd);
    }

    public static uint[] Gui(int pid)
    {
        IntPtr handle = OpenProcess(0x0400 | 0x1000, false, pid);
        if (handle == IntPtr.Zero)
        {
            return new uint[] { 0, 0 };
        }
        uint[] counts = { GetGuiResources(handle, 0), GetGuiResources(handle, 1) };
        CloseHandle(handle);
        return counts;
    }

    public static Dictionary<int, Proc> Snapshot()
    {
        int size = 4 << 20;
        IntPtr buffer;
        while (true)
        {
            buffer = Marshal.AllocHGlobal(size);
            int needed;
            int status = NtQuerySystemInformation(SystemProcessInformation, buffer, size, out needed);
            if (status == 0)
            {
                break;
            }
            Marshal.FreeHGlobal(buffer);
            if ((uint)status != InfoLengthMismatch)
            {
                throw new InvalidOperationException("NtQuerySystemInformation failed: 0x" + status.ToString("X8"));
            }
            size = Math.Max(size * 2, needed + 65536);
        }
        var all = new Dictionary<int, Proc>();
        try
        {
            long offset = 0;
            while (true)
            {
                IntPtr entry = IntPtr.Add(buffer, (int)offset);
                int next = Marshal.ReadInt32(entry, 0x00);
                int threads = Marshal.ReadInt32(entry, 0x04);
                var proc = new Proc
                {
                    Threads = threads,
                    PrivateWs = Marshal.ReadInt64(entry, 0x08),
                    Cycles = Marshal.ReadInt64(entry, 0x18),
                    Created = Marshal.ReadInt64(entry, 0x20),
                    Ticks = Marshal.ReadInt64(entry, 0x28) + Marshal.ReadInt64(entry, 0x30),
                    Pid = (int)Marshal.ReadIntPtr(entry, 0x50).ToInt64(),
                    Parent = (int)Marshal.ReadIntPtr(entry, 0x58).ToInt64(),
                    Handles = Marshal.ReadInt32(entry, 0x60),
                    Ws = Marshal.ReadInt64(entry, 0x90),
                    PrivateBytes = Marshal.ReadInt64(entry, 0xC8),
                };
                int length = Marshal.ReadInt16(entry, 0x38) & 0xFFFF;
                IntPtr name = Marshal.ReadIntPtr(entry, 0x40);
                proc.Name = "";
                if (name != IntPtr.Zero)
                {
                    proc.Name = Marshal.PtrToStringUni(name, length / 2);
                }
                for (int t = 0; t < threads; t++)
                {
                    int thread = 0x100 + t * 0x50;
                    long switches = (uint)Marshal.ReadInt32(entry, thread + 0x40);
                    proc.Switches += switches;
                    proc.ThreadSwitches[Marshal.ReadIntPtr(entry, thread + 0x30).ToInt64()] = switches;
                }
                all[proc.Pid] = proc;
                if (next == 0)
                {
                    break;
                }
                offset += next;
            }
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
        return all;
    }
}
