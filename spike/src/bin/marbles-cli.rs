#[path = "../mcp.rs"]
mod mcp;
#[allow(dead_code)]
#[path = "../setup.rs"]
mod setup;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use serde_json::Value;
use windows::core::{factory, Error, Interface, HSTRING};
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{E_FAIL, GENERIC_WRITE, HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGR, IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

const PORT: u16 = 47821;
const CONNECT: Duration = Duration::from_secs(2);
const HOLD: Duration = Duration::from_secs(620);
const MARGIN: i32 = 24;
const MOST_FRAMES: usize = 100;
const FIRST_FRAME: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(2);
const FEED: &str = "https://github.com/brunomikoski/marbles-releases";
const GUIDE: &str = include_str!("../../../GUIDELINES.md");

const USAGE: &str = "\
marbles-cli: drive a running Marbles from the command line

usage:
  marbles-cli state                  print what the dock shows, as JSON
  marbles-cli guide                  print the island guidelines of this version: how to build
                                     your own marble (read \"Build an island\" first)
  marbles-cli send <route> [body]    post to the dock's inbox and print the reply
                                     body: JSON text, @file, or stdin when left out
                                     route: island/<id> for your own island (GUIDELINES.md,
                                     \"Build an island\"), island/<id>/clear, agent/event for
                                     an AI agent (\"Connect an AI agent\"), sim/state, ...
  marbles-cli card open|close        open or close the card
  marbles-cli card open <island>     open the card of the island named, handing over from the
                                     card that is open
  marbles-cli card next|prev|today   step the open card to its next or previous page, or back to
                                     the first (the calendar's days, the markets' weeks)
  marbles-cli press <key> [answer]   open a row, flip a switch on the open card, or answer a
                                     prompt (answers count from 0)
  marbles-cli slide <key> <value>    set a slider on the open card, from 0 to 1: media|volume 0.4
  marbles-cli type <text>            type into the text box of the open card, such as Feedback's
  marbles-cli key <name>             press a key in that text box: enter sends, escape closes the
                                     card, back deletes a character, newline breaks the line
  marbles-cli menu [island]          print the right-click menu of an island, as JSON: the one
                                     named, else the one last pointed at
  marbles-cli menu tray              print the menu of the Marbles icon in the notification area
  marbles-cli menu open|close        open the right-click menu over the island, or close it
  marbles-cli menu key <key>         press a key in the open menu: up, down, left, right, enter,
                                     esc, home or end
  marbles-cli gear [island]          print the settings panel behind an island's gear, as JSON
  marbles-cli gear open [island]     open the card and its settings popup
  marbles-cli settings open [target] open the settings popup (app, integrations, general,
                                     or an island id)
  marbles-cli settings close         close the settings popup
  marbles-cli detect                 scan this PC for known apps and set up their marbles
  marbles-cli pick <id>              run a menu entry by its id, such as set:clocks:cities:tokyo
  marbles-cli settings <island> [body]
                                     print an island's settings and their choices; with a body,
                                     change them first: '{\"cities\":[\"lisbon\",\"tokyo\"]}'
  marbles-cli move <island> <x> [bar]
                                     drop an island x pixels from the start of the taskbar: it
                                     joins the marbles at the nearer end of that free stretch; a
                                     negative x counts from its end, and auto sends it back to
                                     the row. bar: a taskbar's number or the end of its name,
                                     from `marbles-cli state` (bars). Marbles size themselves.
  marbles-cli pointer down|move <x> <y>
  marbles-cli pointer up [<x> <y>]
  marbles-cli pointer hold           press, drag and release the pointer at a screen point, or
                                     hold it still: drags, merges, splits and pulls a marble off
                                     the dock as a mouse would. While the settings popup is open
                                     it points there instead: press, drag its scrollbar, release
  marbles-cli shot <file.png> [frames] [ms]
                                     save the island, the open card and the open menu as a PNG,
                                     as the screen shows them, motion included; with frames,
                                     take that many, ms apart (default 100), as file-01.png, ...
  marbles-cli quit                   close the dock
  marbles-cli update                 check for a new Marbles and download it; the dock applies it
                                     at the next quiet moment. Says so when Marbles is not installed
  marbles-cli setup                  connect Claude Code to Marbles (its hooks, after a backup of
                                     its settings.json), install the Marbles skill for Claude, and
                                     add the Marbles MCP server to Claude Desktop (after a backup of
                                     its claude_desktop_config.json). Needs no running dock; safe
                                     to run again
  marbles-cli disconnect             undo what Marbles added to Claude Code, Claude Desktop and
                                     Antigravity (hooks, status line, skill, MCP server), after a
                                     backup of each file it changes. Uninstalling Marbles does the
                                     same. Needs no running dock
  marbles-cli mcp                    serve the dock to an AI app as an MCP server over stdin and
                                     stdout, for apps that cannot run commands, such as Claude
                                     Desktop's chat. `setup` adds it to Claude Desktop

SMART_DOCK_PORT picks another port (default 47821), for a test dock beside the real one.
exit codes: 0 done, 1 the dock is not running or failed, 2 bad usage
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match words.as_slice() {
        ["state"] => post("dock/state", b""),
        ["guide"] => Ok(GUIDE.trim_end().to_string()),
        ["card", "open"] => post("dock/card/open", b""),
        ["card", "open", island] => post(&format!("dock/card/open?island={island}"), b""),
        ["card", "close"] => post("dock/card/close", b""),
        ["card", "next"] => post("dock/card/turn?step=1", b""),
        ["card", "prev"] => post("dock/card/turn?step=-1", b""),
        ["card", "today"] => post("dock/card/turn?step=0", b""),
        ["press", key] => post(&format!("dock/press?key={key}"), b""),
        ["press", key, answer] => post(&format!("dock/press?key={key}&answer={answer}"), b""),
        ["slide", key, value] => post(&format!("dock/press?key={key}&value={value}"), b""),
        ["type", text] => post("dock/type", text.as_bytes()),
        ["key", name] => post(&format!("dock/key?name={name}"), b""),
        ["menu"] => post("dock/menu", b""),
        ["menu", "open"] => post("dock/menu/open", b""),
        ["menu", "close"] => post("dock/menu/close", b""),
        ["menu", "key", name] => post(&format!("dock/menu/key?name={name}"), b""),
        ["menu", "tray"] => post("dock/menu?tray", b""),
        ["menu", island] => post(&format!("dock/menu?island={island}"), b""),
        ["pick", id] => post(&format!("dock/pick?id={id}"), b""),
        ["gear"] => post("dock/gear", b""),
        ["gear", "open"] => post("dock/gear/open", b""),
        ["gear", "open", island] => post(&format!("dock/gear/open?island={island}"), b""),
        ["gear", island] => post(&format!("dock/gear?island={island}"), b""),
        ["settings", "open"] => post("dock/settings/open", b""),
        ["settings", "open", target] => post(&format!("dock/settings/open?target={target}"), b""),
        ["settings", "close"] => post("dock/settings/close", b""),
        ["detect"] => post("dock/detect", b""),
        ["settings", island] => post(&format!("settings/{island}"), b""),
        ["settings", island, body] => load(body).and_then(|body| post(&format!("settings/{island}"), &body)),
        ["move", island, x] => post(&format!("dock/move?island={island}&x={x}"), b""),
        ["move", island, x, bar] => post(&format!("dock/move?island={island}&x={x}&bar={bar}"), b""),
        ["pointer", action @ ("down" | "move"), x, y] => post(&format!("dock/pointer?do={action}&x={x}&y={y}"), b""),
        ["pointer", "up", x, y] => post(&format!("dock/pointer?do=up&x={x}&y={y}"), b""),
        ["pointer", action @ ("up" | "hold")] => post(&format!("dock/pointer?do={action}"), b""),
        ["send", route] => stdin().and_then(|body| post(route, &body)),
        ["send", route, body] => load(body).and_then(|body| post(route, &body)),
        ["shot", file] => shot(file, "1", "0"),
        ["shot", file, frames] => shot(file, frames, "100"),
        ["shot", file, frames, ms] => shot(file, frames, ms),
        ["quit"] => post("dock/quit", b"").map(|_| String::new()),
        ["update"] => update(),
        ["setup"] => setup(),
        ["disconnect"] => Ok(setup::disconnect_all(port()).join("\n")),
        ["mcp"] => mcp::serve(GUIDE, &post),
        ["help" | "--help" | "-h"] => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(text) => {
            if !text.is_empty() {
                println!("{text}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("marbles-cli: {error}");
            ExitCode::from(1)
        }
    }
}

fn port() -> u16 {
    std::env::var("SMART_DOCK_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(PORT)
}

fn setup() -> Result<String, String> {
    let dir = setup::folder().ok_or("USERPROFILE is not set, so there is no home folder to set up")?;
    let mut lines = setup::claude(&dir, port()).lines();
    lines.push(mcp::register(port()));
    Ok(lines.join("\n"))
}

fn post(path: &str, body: &[u8]) -> Result<String, String> {
    let port = port();
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream =
        TcpStream::connect_timeout(&address, CONNECT).map_err(|_| format!("Marbles is not running (nothing on 127.0.0.1:{port})"))?;
    stream.set_read_timeout(Some(HOLD)).map_err(|e| e.to_string())?;
    let path = path.trim_start_matches('/');
    let head = format!("POST /{path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(body).map_err(|e| e.to_string())?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&response);
    let Some((_, reply)) = text.split_once("\r\n\r\n") else {
        return Err("the dock sent no reply".into());
    };
    if let Some(error) = serde_json::from_str::<Value>(reply).ok().and_then(|v| v["error"].as_str().map(str::to_string)) {
        return Err(error);
    }
    Ok(reply.to_string())
}

fn stdin() -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    std::io::stdin().read_to_end(&mut body).map_err(|e| e.to_string())?;
    Ok(body)
}

fn update() -> Result<String, String> {
    let source = velopack::sources::GithubSource::new(FEED, None, false);
    let manager = match velopack::UpdateManager::new(source, None, None) {
        Ok(manager) => manager,
        Err(velopack::Error::NotInstalled(_)) => return Ok("not installed: only an installed Marbles updates itself".into()),
        Err(e) => return Err(format!("update check failed: {e}")),
    };
    let running = manager.get_current_version_as_string();
    let found = manager.check_for_updates().map_err(|e| format!("update check failed: {e}"))?;
    let velopack::UpdateCheck::UpdateAvailable(update) = found else {
        return Ok(format!("up to date: {running}"));
    };
    let version = update.TargetFullRelease.Version.clone();
    manager.download_updates(&update, None).map_err(|e| format!("download of {version} failed: {e}"))?;
    Ok(format!("downloaded {version} (running {running}): the dock applies it at the next quiet moment"))
}

fn load(body: &str) -> Result<Vec<u8>, String> {
    match body.strip_prefix('@') {
        Some(file) => std::fs::read(file).map_err(|e| format!("{file}: {e}")),
        None => Ok(body.as_bytes().to_vec()),
    }
}

fn shot(file: &str, frames: &str, every: &str) -> Result<String, String> {
    let Some(frames) = frames.parse::<usize>().ok().filter(|n| (1..=MOST_FRAMES).contains(n)) else {
        return Err(format!("frames must be a whole number from 1 to {MOST_FRAMES}"));
    };
    let Ok(every) = every.parse::<u64>() else {
        return Err("ms must be a whole number of milliseconds".into());
    };
    let state: Value = serde_json::from_str(&post("dock/state", b"")?).map_err(|e| e.to_string())?;
    let mut rects: Vec<[i32; 4]> =
        [&state["island"]["rect"], &state["card"]["rect"], &state["settings"]["rect"]].into_iter().filter_map(rect).collect();
    let panels = state["menu"]["panels"].as_array().cloned().unwrap_or_default();
    rects.extend(panels.iter().filter_map(|panel| rect(&panel["rect"])));
    let Some(area) = rects.into_iter().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]) else {
        return Err("the island is hidden".into());
    };
    let wanted = RECT { left: area[0] - MARGIN, top: area[1] - MARGIN, right: area[2] + MARGIN, bottom: area[3] + MARGIN };
    let files = numbered(file, frames);
    let [width, height] = capture(wanted, &files, Duration::from_millis(every)).map_err(|e| e.message())?;
    Ok(files.iter().map(|file| format!("{file} {width}x{height}")).collect::<Vec<_>>().join("\n"))
}

fn numbered(file: &str, frames: usize) -> Vec<String> {
    if frames == 1 {
        return vec![file.to_string()];
    }
    let path = Path::new(file);
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
    let stem = path.with_extension("");
    (1..=frames).map(|n| format!("{}-{n:02}.{extension}", stem.display())).collect()
}

fn rect(value: &Value) -> Option<[i32; 4]> {
    let list = value.as_array()?;
    let mut out = [0; 4];
    for (slot, item) in out.iter_mut().zip(list) {
        *slot = item.as_i64()? as i32;
    }
    Some(out)
}

fn capture(wanted: RECT, files: &[String], every: Duration) -> windows::core::Result<[u32; 2]> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let monitor = MonitorFromRect(&wanted, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let screen = info.rcMonitor;
        let [left, top] = [wanted.left.max(screen.left) - screen.left, wanted.top.max(screen.top) - screen.top];
        let [right, bottom] = [wanted.right.min(screen.right) - screen.left, wanted.bottom.min(screen.bottom) - screen.top];
        if right <= left {
            return Err(Error::new(E_FAIL, "the island is off every screen"));
        }
        if bottom <= top {
            return Err(Error::new(E_FAIL, "the island is off every screen"));
        }
        let crop = D3D11_BOX { left: left as u32, top: top as u32, front: 0, right: right as u32, bottom: bottom as u32, back: 1 };
        let size = [crop.right - crop.left, crop.bottom - crop.top];

        let mut device = None;
        let mut context = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let device = device.ok_or_else(Error::empty)?;
        let context = context.ok_or_else(Error::empty)?;
        let direct3d: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
        let item: GraphicsCaptureItem = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForMonitor(monitor)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&direct3d, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size()?)?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size[0],
            Height: size[1],
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging = None;
        device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        let staging = staging.ok_or_else(Error::empty)?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        session.StartCapture()?;
        let saved = record(&pool, &Readback { context, staging, crop, wic }, files, every);
        let _ = session.Close();
        let _ = pool.Close();
        saved.map(|_| size)
    }
}

struct Readback {
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    crop: D3D11_BOX,
    wic: IWICImagingFactory,
}

fn record(pool: &Direct3D11CaptureFramePool, readback: &Readback, files: &[String], every: Duration) -> windows::core::Result<()> {
    let mut frame = first_frame(pool)?;
    let started = Instant::now();
    for (index, file) in files.iter().enumerate() {
        let due = started + every * index as u32;
        while Instant::now() < due {
            std::thread::sleep(POLL);
            newest(pool, &mut frame);
        }
        newest(pool, &mut frame);
        readback.save(&frame, file)?;
    }
    frame.Close()
}

fn first_frame(pool: &Direct3D11CaptureFramePool) -> windows::core::Result<Direct3D11CaptureFrame> {
    let opened = Instant::now();
    loop {
        if let Ok(frame) = pool.TryGetNextFrame() {
            return Ok(frame);
        }
        if opened.elapsed() > FIRST_FRAME {
            return Err(Error::new(E_FAIL, "Windows.Graphics.Capture sent no frame of the screen"));
        }
        std::thread::sleep(POLL);
    }
}

fn newest(pool: &Direct3D11CaptureFramePool, frame: &mut Direct3D11CaptureFrame) {
    while let Ok(next) = pool.TryGetNextFrame() {
        let _ = std::mem::replace(frame, next).Close();
    }
}

impl Readback {
    fn save(&self, frame: &Direct3D11CaptureFrame, file: &str) -> windows::core::Result<()> {
        let [width, height] = [(self.crop.right - self.crop.left) as usize, (self.crop.bottom - self.crop.top) as usize];
        let mut pixels = Vec::with_capacity(width * height * 4);
        unsafe {
            let texture: ID3D11Texture2D = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
            self.context.CopySubresourceRegion(&self.staging, 0, 0, 0, 0, &texture, 0, Some(&self.crop));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for row in 0..height {
                let start = (mapped.pData as *const u8).add(row * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(start, width * 4));
            }
            self.context.Unmap(&self.staging, 0);
            let source =
                self.wic.CreateBitmapFromMemory(width as u32, height as u32, &GUID_WICPixelFormat32bppBGR, width as u32 * 4, &pixels)?;
            let stream = self.wic.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
            let encoder = self.wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut png = None;
            encoder.CreateNewFrame(&mut png, std::ptr::null_mut())?;
            let png = png.ok_or_else(Error::empty)?;
            png.Initialize(None)?;
            png.WriteSource(&source, std::ptr::null())?;
            png.Commit()?;
            encoder.Commit()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = include_str!("../../../skills/marbles/SKILL.md");

    #[test]
    fn several_frames_are_numbered_beside_the_file_named() {
        assert_eq!(numbered("out/card.png", 1), ["out/card.png"]);
        assert_eq!(numbered("out/card.png", 3), ["out/card-01.png", "out/card-02.png", "out/card-03.png"]);
        assert_eq!(numbered("card", 2), ["card-01.png", "card-02.png"]);
    }

    #[test]
    fn every_command_the_skill_names_is_in_the_usage() {
        let commands: Vec<&str> = SKILL
            .split("marbles-cli ")
            .skip(1)
            .filter_map(|rest| rest.split(|c: char| !c.is_ascii_lowercase()).next())
            .filter(|word| !word.is_empty())
            .collect();
        assert!(commands.contains(&"guide"));
        for command in commands {
            assert!(
                USAGE.contains(&format!("marbles-cli {command}")),
                "the skill names `marbles-cli {command}`, which the usage does not list"
            );
        }
    }

    #[test]
    fn the_guide_has_the_sections_the_skill_points_to() {
        for section in [
            "Build an island",
            "Kinds of island",
            "One example per kind",
            "Body",
            "Settings for your island",
            "Keep it up to date",
            "Packages",
            "Rules the dock enforces",
            "Connect an AI agent",
        ] {
            assert!(SKILL.contains(&format!("\"{section}\"")), "the skill no longer points to \"{section}\"");
            let heading = GUIDE.lines().any(|line| line.trim_start_matches('#').trim() == section && line.starts_with('#'));
            assert!(heading, "GUIDELINES.md has no \"{section}\" heading, which the skill points to");
        }
    }
}
