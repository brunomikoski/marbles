use std::ffi::c_void;
use std::mem::size_of;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, D3DKMTQueryStatistics, D3DKMT_ADAPTER_PERFDATA,
    D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO, D3DKMT_QUERYSTATISTICS, D3DKMT_QUERYSTATISTICS_ADAPTER,
    D3DKMT_QUERYSTATISTICS_NODE, D3DKMT_QUERYSTATISTICS_PHYSICAL_ADAPTER, D3DKMT_QUERYSTATISTICS_QUERY_NODE,
    D3DKMT_QUERYSTATISTICS_QUERY_PHYSICAL_ADAPTER, D3DKMT_QUERYSTATISTICS_QUERY_SEGMENT, D3DKMT_QUERYSTATISTICS_SEGMENT,
    KMTQAITYPE_ADAPTERPERFDATA,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, FILETIME, LUID};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, DXGI_ADAPTER_DESC1};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Power::{
    CallNtPowerInformation, GetSystemPowerStatus, ProcessorInformation, PROCESSOR_POWER_INFORMATION, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

use crate::inbox::Post;
use crate::toggles::{self, Plan};

pub const ROUTE: &str = "hardware";
pub const SAMPLE_PATH: &str = "sample";

const DEFAULT_INTERVAL: Duration = Duration::from_secs(3);
const FAST_INTERVAL: Duration = Duration::from_secs(1);
const PRIME_WAIT: Duration = Duration::from_millis(250);
const DISK_EVERY: Duration = Duration::from_secs(30);
const DRIVE_FIXED: u32 = 3;
const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
const IF_TYPE_TUNNEL: u32 = 131;
const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;
const PROCESSOR_KEY: PCWSTR = w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
const MAX_DISKS: usize = 4;

pub enum Control {
    State { active: bool, fast: bool },
    Interval(Duration),
    Once,
}

#[derive(Clone)]
pub struct Remote(Sender<Control>);

impl Remote {
    pub fn set_state(&self, active: bool, fast: bool) {
        let _ = self.0.send(Control::State { active, fast });
    }

    pub fn set_interval(&self, interval: Duration) {
        let _ = self.0.send(Control::Interval(interval));
    }

    pub fn sample_once(&self) {
        let _ = self.0.send(Control::Once);
    }
}

pub struct Listener(Receiver<Control>);

pub fn channel() -> (Remote, Listener) {
    let (tx, rx) = mpsc::channel();
    (Remote(tx), Listener(rx))
}

#[derive(Clone, PartialEq, Debug)]
pub struct DiskInfo {
    pub letter: String,
    pub used: u64,
    pub total: u64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct BatteryInfo {
    pub percent: u8,
    pub plugged: bool,
    pub charging: bool,
    pub secs_left: Option<u32>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Snapshot {
    pub cpu_pct: f32,
    pub cpu_mhz: u32,
    pub cpu_name: String,
    pub threads: u32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub mem_pct: f32,
    pub gpu_pct: Option<f32>,
    pub gpu_name: String,
    pub vram_used: u64,
    pub vram_total: u64,
    pub gpu_temp_c: Option<f32>,
    pub gpu_fan_rpm: Option<u32>,
    pub net_down_bps: u64,
    pub net_up_bps: u64,
    pub disks: Vec<DiskInfo>,
    pub battery: Option<BatteryInfo>,
    pub uptime_secs: u64,
    pub fast_plan: Option<bool>,
    pub mic_muted: Option<bool>,
}

impl Snapshot {
    pub fn to_json(&self) -> Value {
        json!({
            "cpu_pct": self.cpu_pct,
            "cpu_mhz": self.cpu_mhz,
            "cpu_name": self.cpu_name,
            "threads": self.threads,
            "mem_used": self.mem_used,
            "mem_total": self.mem_total,
            "mem_pct": self.mem_pct,
            "gpu_pct": self.gpu_pct,
            "gpu_name": self.gpu_name,
            "vram_used": self.vram_used,
            "vram_total": self.vram_total,
            "gpu_temp_c": self.gpu_temp_c,
            "gpu_fan_rpm": self.gpu_fan_rpm,
            "net_down_bps": self.net_down_bps,
            "net_up_bps": self.net_up_bps,
            "disks": self.disks.iter().map(|disk| json!({
                "letter": disk.letter,
                "used": disk.used,
                "total": disk.total,
            })).collect::<Vec<Value>>(),
            "battery": self.battery.as_ref().map(|bat| json!({
                "percent": bat.percent,
                "plugged": bat.plugged,
                "charging": bat.charging,
                "secs_left": bat.secs_left,
            })),
            "uptime_secs": self.uptime_secs,
            "fast_plan": self.fast_plan,
            "mic_muted": self.mic_muted,
        })
    }

    pub fn from_json(value: &Value) -> Result<Self, String> {
        let Some(obj) = value.as_object() else {
            return Err("hardware sample must be a JSON object".into());
        };
        let cpu_pct = obj.get("cpu_pct").and_then(Value::as_f64).ok_or("missing cpu_pct")? as f32;
        let mem_pct = obj.get("mem_pct").and_then(Value::as_f64).ok_or("missing mem_pct")? as f32;
        let disks = obj
            .get("disks")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|item| {
                        let letter = item["letter"].as_str()?.to_string();
                        let used = item["used"].as_u64()?;
                        let total = item["total"].as_u64()?;
                        Some(DiskInfo { letter, used, total })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let battery = obj.get("battery").and_then(|bat| {
            let map = bat.as_object()?;
            let percent = map.get("percent")?.as_u64()?.min(100) as u8;
            let plugged = map.get("plugged").and_then(Value::as_bool).unwrap_or(false);
            let charging = map.get("charging").and_then(Value::as_bool).unwrap_or(false);
            let secs_left = map.get("secs_left").and_then(Value::as_u64).map(|s| s as u32);
            Some(BatteryInfo { percent, plugged, charging, secs_left })
        });
        Ok(Self {
            cpu_pct: cpu_pct.clamp(0.0, 100.0),
            cpu_mhz: obj.get("cpu_mhz").and_then(Value::as_u64).unwrap_or(0) as u32,
            cpu_name: obj.get("cpu_name").and_then(Value::as_str).unwrap_or_default().to_string(),
            threads: obj.get("threads").and_then(Value::as_u64).unwrap_or(0) as u32,
            mem_used: obj.get("mem_used").and_then(Value::as_u64).unwrap_or(0),
            mem_total: obj.get("mem_total").and_then(Value::as_u64).unwrap_or(0),
            mem_pct: mem_pct.clamp(0.0, 100.0),
            gpu_pct: obj.get("gpu_pct").and_then(Value::as_f64).map(|v| (v as f32).clamp(0.0, 100.0)),
            gpu_name: obj.get("gpu_name").and_then(Value::as_str).unwrap_or_default().to_string(),
            vram_used: obj.get("vram_used").and_then(Value::as_u64).unwrap_or(0),
            vram_total: obj.get("vram_total").and_then(Value::as_u64).unwrap_or(0),
            gpu_temp_c: obj.get("gpu_temp_c").and_then(Value::as_f64).map(|v| v as f32),
            gpu_fan_rpm: obj.get("gpu_fan_rpm").and_then(Value::as_u64).map(|v| v as u32),
            net_down_bps: obj.get("net_down_bps").and_then(Value::as_u64).unwrap_or(0),
            net_up_bps: obj.get("net_up_bps").and_then(Value::as_u64).unwrap_or(0),
            disks,
            battery,
            uptime_secs: obj.get("uptime_secs").and_then(Value::as_u64).unwrap_or(0),
            fast_plan: obj.get("fast_plan").and_then(Value::as_bool),
            mic_muted: obj.get("mic_muted").and_then(Value::as_bool),
        })
    }
}

pub fn watch(listener: Listener, post: Post) {
    let Ok(_) = std::thread::Builder::new().name("hardware".into()).spawn(move || run(listener.0, &post)) else {
        note!("hardware watcher failed to start");
        return;
    };
}

fn run(rx: Receiver<Control>, post: &Post) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut probe = Probe::new();
    let mut active = false;
    let mut fast = false;
    let mut interval = DEFAULT_INTERVAL;
    let mut primed = false;

    loop {
        if !active {
            let Ok(first) = rx.recv() else {
                return;
            };
            let mut once = apply_control(first, &mut active, &mut fast, &mut interval);
            while let Ok(next) = rx.try_recv() {
                once |= apply_control(next, &mut active, &mut fast, &mut interval);
            }
            if !active && !once {
                continue;
            }
            if !primed {
                probe.prime();
                if !sleep_control(&rx, PRIME_WAIT, &mut active, &mut fast, &mut interval) {
                    return;
                }
                primed = true;
                if !active && !once {
                    continue;
                }
            }
            send_sample(&mut probe, post);
            if !active {
                primed = false;
                continue;
            }
        }

        let wait = if fast { FAST_INTERVAL } else { interval };
        match rx.recv_timeout(wait) {
            Ok(first) => {
                let was_active = active;
                let mut once = apply_control(first, &mut active, &mut fast, &mut interval);
                while let Ok(next) = rx.try_recv() {
                    once |= apply_control(next, &mut active, &mut fast, &mut interval);
                }
                if !active && !once {
                    primed = false;
                    continue;
                }
                if (!was_active || once) && !primed {
                    probe.prime();
                    if !sleep_control(&rx, PRIME_WAIT, &mut active, &mut fast, &mut interval) {
                        return;
                    }
                    primed = true;
                }
                send_sample(&mut probe, post);
                if !active {
                    primed = false;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                send_sample(&mut probe, post);
                primed = true;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn apply_control(control: Control, active: &mut bool, fast: &mut bool, interval: &mut Duration) -> bool {
    match control {
        Control::State { active: a, fast: f } => {
            *active = a;
            *fast = f;
            false
        }
        Control::Interval(d) => {
            *interval = d.max(FAST_INTERVAL);
            false
        }
        Control::Once => true,
    }
}

fn sleep_control(rx: &Receiver<Control>, dur: Duration, active: &mut bool, fast: &mut bool, interval: &mut Duration) -> bool {
    let deadline = Instant::now() + dur;
    loop {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return true;
        };
        if left.is_zero() {
            return true;
        }
        match rx.recv_timeout(left) {
            Ok(control) => {
                apply_control(control, active, fast, interval);
            }
            Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

fn send_sample(probe: &mut Probe, post: &Post) {
    let snapshot = probe.sample();
    let bytes = snapshot.to_json().to_string().into_bytes();
    post.send(ROUTE, SAMPLE_PATH, bytes);
}

#[derive(Clone, Copy)]
struct CpuTimes {
    idle: u64,
    kernel: u64,
    user: u64,
}

#[derive(Clone)]
struct GpuAdapter {
    luid: LUID,
    name: String,
    vram_total: u64,
    segments: u32,
    nodes: u32,
    node_running: Vec<i64>,
    failures: u32,
}

pub struct Probe {
    cpu_name: String,
    threads: u32,
    prev_cpu: Option<CpuTimes>,
    gpu: Option<GpuAdapter>,
    prev_gpu_at: Option<Instant>,
    prev_net: Option<(u64, u64, Instant)>,
    disks: Vec<DiskInfo>,
    disks_at: Option<Instant>,
    mic: Option<IAudioEndpointVolume>,
    plans: Vec<Plan>,
}

impl Probe {
    pub fn new() -> Self {
        let cpu_name = short_cpu_name(&read_processor_name());
        let threads = std::thread::available_parallelism().map_or(0, |n| n.get() as u32);
        let gpu = discover_gpu();
        Self {
            cpu_name,
            threads,
            prev_cpu: None,
            gpu,
            prev_gpu_at: None,
            prev_net: None,
            disks: Vec::new(),
            disks_at: None,
            mic: None,
            plans: Vec::new(),
        }
    }

    pub fn prime(&mut self) {
        self.prev_cpu = read_cpu_times();
        self.prev_net = read_net_octets().map(|(rx, tx)| (rx, tx, Instant::now()));
        if let Some(gpu) = &mut self.gpu {
            for node in 0..gpu.nodes {
                if let Some(running) = query_node_running(gpu.luid, node) {
                    if let Some(slot) = gpu.node_running.get_mut(node as usize) {
                        *slot = running;
                    }
                }
            }
            self.prev_gpu_at = Some(Instant::now());
        }
    }

    pub fn sample(&mut self) -> Snapshot {
        let now = Instant::now();
        let cpu_pct = match (self.prev_cpu, read_cpu_times()) {
            (Some(prev), Some(curr)) => {
                self.prev_cpu = Some(curr);
                cpu_percent(prev.idle, prev.kernel, prev.user, curr.idle, curr.kernel, curr.user)
            }
            (None, Some(curr)) => {
                self.prev_cpu = Some(curr);
                0.0
            }
            _ => 0.0,
        };
        let cpu_mhz = read_cpu_mhz(self.threads);
        let (mem_used, mem_total, mem_pct) = read_memory();

        let (gpu_pct, gpu_name, vram_used, vram_total, gpu_temp_c, gpu_fan_rpm) = self.sample_gpu(now);

        let (net_down_bps, net_up_bps) = match (self.prev_net, read_net_octets()) {
            (Some((prx, ptx, pat)), Some((rx, tx))) => {
                self.prev_net = Some((rx, tx, now));
                let elapsed = now.saturating_duration_since(pat);
                (rate_bytes_per_sec(prx, rx, elapsed), rate_bytes_per_sec(ptx, tx, elapsed))
            }
            (None, Some((rx, tx))) => {
                self.prev_net = Some((rx, tx, now));
                (0, 0)
            }
            _ => (0, 0),
        };

        if self.disks_at.is_none_or(|at| now.saturating_duration_since(at) >= DISK_EVERY) {
            self.disks = read_disks();
            self.mic = toggles::microphone();
            self.plans = toggles::plans();
            self.disks_at = Some(now);
        }

        Snapshot {
            cpu_pct,
            cpu_mhz,
            cpu_name: self.cpu_name.clone(),
            threads: self.threads,
            mem_used,
            mem_total,
            mem_pct,
            gpu_pct,
            gpu_name,
            vram_used,
            vram_total,
            gpu_temp_c,
            gpu_fan_rpm,
            net_down_bps,
            net_up_bps,
            disks: self.disks.clone(),
            battery: read_battery(),
            uptime_secs: unsafe { GetTickCount64() } / 1000,
            fast_plan: toggles::fast(&self.plans, toggles::active()),
            mic_muted: self.mic.as_ref().and_then(toggles::muted),
        }
    }

    fn sample_gpu(&mut self, now: Instant) -> (Option<f32>, String, u64, u64, Option<f32>, Option<u32>) {
        if self.gpu.is_none() {
            self.gpu = discover_gpu();
        }
        let Some(gpu) = &mut self.gpu else {
            return (None, String::new(), 0, 0, None, None);
        };
        let elapsed = self.prev_gpu_at.map(|at| now.saturating_duration_since(at));
        let mut max_pct = 0.0f32;
        let mut node_ok = false;
        for node in 0..gpu.nodes {
            let Some(curr) = query_node_running(gpu.luid, node) else {
                continue;
            };
            node_ok = true;
            let prev = gpu.node_running[node as usize];
            gpu.node_running[node as usize] = curr;
            if let Some(elapsed) = elapsed {
                let pct = gpu_node_percent(prev, curr, elapsed);
                if pct > max_pct {
                    max_pct = pct;
                }
            }
        }
        self.prev_gpu_at = Some(now);
        let vram_used = query_vram_used(gpu.luid, gpu.segments).min(gpu.vram_total);
        let (temp_c, fan_rpm) = query_gpu_perf(gpu.luid);

        if !node_ok && gpu.nodes > 0 {
            gpu.failures += 1;
            if gpu.failures >= 3 {
                self.gpu = discover_gpu();
                self.prev_gpu_at = None;
            }
            return (None, String::new(), 0, 0, None, None);
        }
        gpu.failures = 0;
        let pct = (gpu.nodes > 0).then_some(max_pct.clamp(0.0, 100.0));
        (pct, gpu.name.clone(), vram_used, gpu.vram_total, temp_c, fan_rpm)
    }
}

impl Default for Probe {
    fn default() -> Self {
        Self::new()
    }
}

pub fn cpu_percent(prev_idle: u64, prev_kernel: u64, prev_user: u64, idle: u64, kernel: u64, user: u64) -> f32 {
    // GetSystemTimes kernel time includes idle time on Windows.
    let d_idle = idle.saturating_sub(prev_idle);
    let d_kernel = kernel.saturating_sub(prev_kernel);
    let d_user = user.saturating_sub(prev_user);
    let total = d_kernel.saturating_add(d_user);
    if total == 0 {
        return 0.0;
    }
    let busy = total.saturating_sub(d_idle);
    ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
}

pub fn gpu_node_percent(prev_running: i64, curr_running: i64, elapsed: Duration) -> f32 {
    if curr_running <= prev_running {
        return 0.0;
    }
    // WDDM dxgkrnl reports RunningTime in 100-nanosecond ticks despite the WDK header comment.
    let elapsed_ticks = elapsed.as_nanos() / 100;
    if elapsed_ticks == 0 {
        return 0.0;
    }
    let delta = (curr_running - prev_running) as u128;
    ((delta as f64 / elapsed_ticks as f64) * 100.0).clamp(0.0, 100.0) as f32
}

pub fn rate_bytes_per_sec(prev: u64, curr: u64, elapsed: Duration) -> u64 {
    if curr <= prev {
        return 0;
    }
    let secs = elapsed.as_secs_f64();
    if secs <= 0.0 {
        return 0;
    }
    ((curr - prev) as f64 / secs).round() as u64
}

pub fn short_cpu_name(raw: &str) -> String {
    let mut text = raw.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    for noise in ["CPU", "Processor", "with Radeon Graphics"] {
        text = text.replace(noise, "");
    }
    let parts: Vec<&str> = text
        .split_whitespace()
        .filter(|word| {
            let lower = word.to_ascii_lowercase();
            !lower.ends_with("-core") && lower != "gen" && !lower.ends_with("th") && !lower.ends_with("rd") && !lower.ends_with("nd")
        })
        .collect();
    let joined = parts.join(" ");
    if let Some(idx) = joined.find("Ryzen") {
        return joined[idx..].trim().to_string();
    }
    if let Some(idx) = joined.find("Core") {
        return joined[idx..].trim().to_string();
    }
    joined.trim().to_string()
}

pub fn short_gpu_name(raw: &str) -> String {
    let mut text = raw.replace("(R)", "").replace("(TM)", "");
    for prefix in ["NVIDIA ", "AMD ", "Intel(R) ", "Intel "] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest.to_string();
            break;
        }
    }
    text.split_whitespace().collect::<Vec<&str>>().join(" ")
}

fn read_processor_name() -> String {
    let mut buffer = [0u16; 256];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PROCESSOR_KEY,
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return String::new();
    }
    let length = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length]).trim().to_string()
}

fn filetime_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_cpu_times() -> Option<CpuTimes> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    Some(CpuTimes { idle: filetime_u64(idle), kernel: filetime_u64(kernel), user: filetime_u64(user) })
}

fn read_cpu_mhz(threads: u32) -> u32 {
    if threads == 0 {
        return 0;
    }
    let mut info = vec![PROCESSOR_POWER_INFORMATION::default(); threads as usize];
    let size = (info.len() * size_of::<PROCESSOR_POWER_INFORMATION>()) as u32;
    let status = unsafe { CallNtPowerInformation(ProcessorInformation, None, 0, Some(info.as_mut_ptr().cast::<c_void>()), size) };
    if status.is_err() {
        return 0;
    }
    info.iter().map(|p| p.CurrentMhz).max().unwrap_or(0)
}

fn read_memory() -> (u64, u64, f32) {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return (0, 0, 0.0);
    }
    let total = status.ullTotalPhys;
    let used = total.saturating_sub(status.ullAvailPhys);
    let pct = if total > 0 { (used as f64 / total as f64 * 100.0).clamp(0.0, 100.0) as f32 } else { 0.0 };
    (used, total, pct)
}

fn discover_gpu() -> Option<GpuAdapter> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut best: Option<DXGI_ADAPTER_DESC1> = None;
    let mut index = 0u32;
    loop {
        let Ok(adapter): windows::core::Result<IDXGIAdapter1> = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        index += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE) != 0 {
            continue;
        }
        let replace = match &best {
            None => true,
            Some(current) => desc.DedicatedVideoMemory > current.DedicatedVideoMemory,
        };
        if replace {
            best = Some(desc);
        }
    }
    let desc = best?;
    let name_len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
    let name = short_gpu_name(&String::from_utf16_lossy(&desc.Description[..name_len]));
    let (segments, nodes) = query_adapter_counts(desc.AdapterLuid)?;
    Some(GpuAdapter {
        luid: desc.AdapterLuid,
        name,
        vram_total: desc.DedicatedVideoMemory as u64,
        segments,
        nodes,
        node_running: vec![0; nodes as usize],
        failures: 0,
    })
}

fn query_adapter_counts(luid: LUID) -> Option<(u32, u32)> {
    let mut query = D3DKMT_QUERYSTATISTICS { Type: D3DKMT_QUERYSTATISTICS_ADAPTER, AdapterLuid: luid, ..Default::default() };
    // WDK metadata types D3DKMTQueryStatistics's parameter as *const even though the kernel writes QueryResult through it.
    let status = unsafe { D3DKMTQueryStatistics(&mut query as *mut _ as *const _) };
    if status.is_err() {
        return None;
    }
    let info = unsafe { query.QueryResult.AdapterInformation };
    Some((info.NbSegments, info.NodeCount))
}

fn query_node_running(luid: LUID, node: u32) -> Option<i64> {
    let mut query = D3DKMT_QUERYSTATISTICS { Type: D3DKMT_QUERYSTATISTICS_NODE, AdapterLuid: luid, ..Default::default() };
    query.Anonymous.QueryNode = D3DKMT_QUERYSTATISTICS_QUERY_NODE { NodeId: node };
    let status = unsafe { D3DKMTQueryStatistics(&mut query as *mut _ as *const _) };
    if status.is_err() {
        return None;
    }
    Some(unsafe { query.QueryResult.NodeInformation.GlobalInformation.RunningTime })
}

fn query_vram_used(luid: LUID, segments: u32) -> u64 {
    let mut committed = 0u64;
    let mut resident = 0u64;
    for segment in 0..segments {
        let mut query = D3DKMT_QUERYSTATISTICS { Type: D3DKMT_QUERYSTATISTICS_SEGMENT, AdapterLuid: luid, ..Default::default() };
        query.Anonymous.QuerySegment = D3DKMT_QUERYSTATISTICS_QUERY_SEGMENT { SegmentId: segment };
        if unsafe { D3DKMTQueryStatistics(&mut query as *mut _ as *const _) }.is_err() {
            continue;
        }
        let info = unsafe { query.QueryResult.SegmentInformation };
        let system_memory = (info.SegmentProperties._bitfield & 1) != 0;
        if info.Aperture != 0 || system_memory {
            continue;
        }
        committed = committed.saturating_add(info.BytesCommitted);
        resident = resident.saturating_add(info.BytesResident);
    }
    if committed > 0 {
        committed
    } else {
        resident
    }
}

fn query_gpu_perf(luid: LUID) -> (Option<f32>, Option<u32>) {
    let mut query = D3DKMT_QUERYSTATISTICS { Type: D3DKMT_QUERYSTATISTICS_PHYSICAL_ADAPTER, AdapterLuid: luid, ..Default::default() };
    query.Anonymous.QueryPhysAdapter = D3DKMT_QUERYSTATISTICS_QUERY_PHYSICAL_ADAPTER { PhysicalAdapterIndex: 0 };
    if unsafe { D3DKMTQueryStatistics(&mut query as *mut _ as *const _) }.is_ok() {
        let perf = unsafe { query.QueryResult.PhysAdapterInformation.AdapterPerfData };
        let temp = (1..=1500).contains(&perf.Temperature).then_some(perf.Temperature as f32 / 10.0);
        let fan = (perf.FanRPM > 0).then_some(perf.FanRPM);
        if temp.is_some() || fan.is_some() {
            return (temp, fan);
        }
    }

    let mut open = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: luid, hAdapter: 0 };
    if unsafe { D3DKMTOpenAdapterFromLuid(&mut open) }.is_err() || open.hAdapter == 0 {
        return (None, None);
    }
    let mut perf = D3DKMT_ADAPTER_PERFDATA::default();
    let mut info = D3DKMT_QUERYADAPTERINFO {
        hAdapter: open.hAdapter,
        Type: KMTQAITYPE_ADAPTERPERFDATA,
        pPrivateDriverData: (&mut perf as *mut D3DKMT_ADAPTER_PERFDATA).cast(),
        PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
    };
    let ok = unsafe { D3DKMTQueryAdapterInfo(&mut info) }.is_ok();
    let close = D3DKMT_CLOSEADAPTER { hAdapter: open.hAdapter };
    unsafe {
        let _ = D3DKMTCloseAdapter(&close);
    }
    if !ok {
        return (None, None);
    }
    let temp = (1..=1500).contains(&perf.Temperature).then_some(perf.Temperature as f32 / 10.0);
    let fan = (perf.FanRPM > 0).then_some(perf.FanRPM);
    (temp, fan)
}

fn read_net_octets() -> Option<(u64, u64)> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIfTable2(&mut table) }.0 != 0 || table.is_null() {
        return None;
    }
    let rows = unsafe { std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize) };
    let (mut rx, mut tx) = (0u64, 0u64);
    for row in rows {
        if !physical_up_interface(row) {
            continue;
        }
        rx = rx.saturating_add(row.InOctets);
        tx = tx.saturating_add(row.OutOctets);
    }
    unsafe { FreeMibTable(table.cast()) };
    Some((rx, tx))
}

fn physical_up_interface(row: &MIB_IF_ROW2) -> bool {
    if row.OperStatus != IfOperStatusUp {
        return false;
    }
    if row.Type == IF_TYPE_SOFTWARE_LOOPBACK || row.Type == IF_TYPE_TUNNEL {
        return false;
    }
    let flags = row.InterfaceAndOperStatusFlags._bitfield;
    let hardware = (flags & 1) != 0;
    let filter = (flags & 2) != 0;
    hardware && !filter
}

fn read_disks() -> Vec<DiskInfo> {
    let mask = unsafe { GetLogicalDrives() };
    let system_letter = std::env::var("SystemDrive").ok().and_then(|s| s.chars().next()).map(|c| c.to_ascii_uppercase()).unwrap_or('C');
    let mut disks = Vec::new();
    for bit in 0..26u8 {
        if (mask & (1 << bit)) == 0 {
            continue;
        }
        let letter = (b'A' + bit) as char;
        let root = format!("{letter}:\\");
        let wide = HSTRING::from(&root);
        if unsafe { GetDriveTypeW(&wide) } != DRIVE_FIXED {
            continue;
        }
        let (mut total, mut free) = (0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(&wide, None, Some(&mut total), Some(&mut free)) }.is_err() || total == 0 {
            continue;
        }
        disks.push(DiskInfo { letter: letter.to_string(), used: total.saturating_sub(free), total });
    }
    disks.sort_by_key(|disk| {
        let ch = disk.letter.chars().next().unwrap_or('Z').to_ascii_uppercase();
        (ch != system_letter, ch)
    });
    disks.truncate(MAX_DISKS);
    disks
}

fn read_battery() -> Option<BatteryInfo> {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return None;
    }
    if (status.BatteryFlag & 128) != 0 || status.BatteryLifePercent == 255 {
        return None;
    }
    let secs_left = (status.BatteryLifeTime != u32::MAX && status.BatteryLifeTime > 0).then_some(status.BatteryLifeTime);
    Some(BatteryInfo {
        percent: status.BatteryLifePercent.min(100),
        plugged: status.ACLineStatus == 1,
        charging: (status.BatteryFlag & 8) != 0,
        secs_left,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn cpu_percent_accounts_for_idle_inside_kernel_and_handles_edge_cases() {
        assert_eq!(cpu_percent(100, 100, 0, 100, 100, 0), 0.0);
        assert_eq!(cpu_percent(500, 600, 100, 100, 100, 50), 0.0);
        assert!((cpu_percent(1000, 1200, 200, 1300, 1700, 500) - 62.5).abs() < 0.01);
        assert!((cpu_percent(0, 1000, 0, 1000, 2000, 0) - 0.0).abs() < 0.01);
    }

    proptest! {
        #[test]
        fn cpu_percent_is_always_bounded(
            pi in 0u64..10_000_000,
            pk in 0u64..10_000_000,
            pu in 0u64..10_000_000,
            di in 0u64..10_000_000,
            du in 0u64..10_000_000,
            dk_extra in 0u64..10_000_000,
        ) {
            let pct = cpu_percent(pi, pk, pu, pi + di, pk + di + dk_extra, pu + du);
            prop_assert!((0.0..=100.0).contains(&pct));
        }
    }

    #[test]
    fn gpu_and_network_rates_guard_zero_elapsed_and_counter_resets() {
        assert_eq!(gpu_node_percent(1000, 900, Duration::from_secs(1)), 0.0);
        assert_eq!(gpu_node_percent(1000, 2000, Duration::ZERO), 0.0);
        assert!((gpu_node_percent(0, 5_000_000, Duration::from_secs(1)) - 50.0).abs() < 0.01);

        assert_eq!(rate_bytes_per_sec(500, 400, Duration::from_secs(1)), 0);
        assert_eq!(rate_bytes_per_sec(0, 1000, Duration::ZERO), 0);
        assert_eq!(rate_bytes_per_sec(1000, 21000, Duration::from_secs(2)), 10_000);
    }

    #[test]
    fn processor_and_gpu_names_strip_trademarks_and_noise() {
        assert_eq!(short_cpu_name("AMD Ryzen 9 7950X 16-Core Processor"), "Ryzen 9 7950X");
        assert_eq!(short_cpu_name("13th Gen Intel(R) Core(TM) i7-13700K"), "Core i7-13700K");
        assert_eq!(short_gpu_name("NVIDIA GeForce RTX 4090"), "GeForce RTX 4090");
        assert_eq!(short_gpu_name("AMD Radeon(TM) RX 7900 XTX"), "Radeon RX 7900 XTX");
    }

    #[test]
    fn live_probe_reads_this_pc_without_panicking() {
        let mut probe = Probe::new();
        probe.prime();
        let snap = probe.sample();
        assert!((0.0..=100.0).contains(&snap.cpu_pct));
        assert!((0.0..=100.0).contains(&snap.mem_pct));
        assert!(snap.mem_total > 0);
        assert!(!snap.disks.is_empty());
        assert!(snap.uptime_secs > 0);
        if let Some(gpu) = snap.gpu_pct {
            assert!((0.0..=100.0).contains(&gpu));
        }
        let roundtrip = Snapshot::from_json(&snap.to_json()).unwrap();
        assert_eq!(roundtrip, snap);
    }
}
