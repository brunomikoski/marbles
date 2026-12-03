#[path = "../setup.rs"]
mod setup;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::process::ExitCode;
use std::time::Duration;

use serde_json::Value;
use windows::core::HSTRING;
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, CAPTUREBLT, HPALETTE,
    SRCCOPY,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, IWICImagingFactory, WICBitmapEncoderNoCache, WICBitmapIgnoreAlpha,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

const PORT: u16 = 47821;
const CONNECT: Duration = Duration::from_secs(2);
const HOLD: Duration = Duration::from_secs(620);
const MARGIN: i32 = 24;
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
                                     \"Build an island\"), island/<id>/clear, sim/state, ...
  marbles-cli card open|close        open or close the card
  marbles-cli card open <island>     open the card of the island named, handing over from the
                                     card that is open
  marbles-cli card next|prev|today   step the open card to the next or the previous day, or back
                                     to today (a card with days, such as the calendar)
  marbles-cli press <key> [answer]   open a row, or answer its prompt (answers count from 0)
  marbles-cli slide <key> <value>    set a slider on the open card, from 0 to 1: media|volume 0.4
  marbles-cli type <text>            type into the text box of the open card, such as Feedback's
  marbles-cli key <name>             press a key in that text box: enter sends, escape closes the
                                     card, back deletes a character, newline breaks the line
  marbles-cli menu [island]          print the right-click menu of an island, as JSON: the one
                                     named, else the one last pointed at
  marbles-cli menu open|close        open the right-click menu over the island, or close it
  marbles-cli menu key <key>         press a key in the open menu: up, down, left, right, enter,
                                     esc, home or end
  marbles-cli gear [island]          print the settings panel behind an island's gear, as JSON
  marbles-cli gear open [island]     open the card and its settings popup
  marbles-cli settings open [target] open the settings popup (app, integrations, browse, general,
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
  marbles-cli pointer up|hold        press, drag and release the pointer at a screen point, or
                                     hold it still: drags, merges, splits and pulls a marble off
                                     the dock as a mouse would
  marbles-cli shot <file.png>        save the island, the open card and the open menu as a PNG
  marbles-cli quit                   close the dock
  marbles-cli update                 check for a new Marbles and download it; the dock applies it
                                     at the next quiet moment. Says so when Marbles is not installed
  marbles-cli setup                  connect Claude Code to Marbles (its hooks, after a backup of
                                     its settings.json) and install the Marbles skill for Claude.
                                     Needs no running dock; safe to run again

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
        ["pointer", action @ ("up" | "hold")] => post(&format!("dock/pointer?do={action}"), b""),
        ["send", route] => stdin().and_then(|body| post(route, &body)),
        ["send", route, body] => load(body).and_then(|body| post(route, &body)),
        ["shot", file] => shot(file),
        ["quit"] => post("dock/quit", b"").map(|_| String::new()),
        ["update"] => update(),
        ["setup"] => setup(),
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
    let home = std::env::var_os("USERPROFILE").ok_or("USERPROFILE is not set, so there is no home folder to set up")?;
    Ok(setup::claude(std::path::Path::new(&home), port()).join("\n"))
}

fn post(path: &str, body: &[u8]) -> Result<String, String> {
    let port = port();
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream =
        TcpStream::connect_timeout(&address, CONNECT).map_err(|_| format!("Smart Dock is not running (nothing on 127.0.0.1:{port})"))?;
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

fn shot(file: &str) -> Result<String, String> {
    let state: Value = serde_json::from_str(&post("dock/state", b"")?).map_err(|e| e.to_string())?;
    let mut rects: Vec<[i32; 4]> =
        [&state["island"]["rect"], &state["card"]["rect"], &state["settings"]["rect"]].into_iter().filter_map(rect).collect();
    let panels = state["menu"]["panels"].as_array().cloned().unwrap_or_default();
    rects.extend(panels.iter().filter_map(|panel| rect(&panel["rect"])));
    let Some(area) = rects.into_iter().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]) else {
        return Err("the island is hidden".into());
    };
    let [left, top, right, bottom] = [area[0] - MARGIN, area[1] - MARGIN, area[2] + MARGIN, area[3] + MARGIN];
    capture(left, top, right - left, bottom - top, file).map_err(|e| e.message())?;
    Ok(format!("{file} {}x{}", right - left, bottom - top))
}

fn rect(value: &Value) -> Option<[i32; 4]> {
    let list = value.as_array()?;
    let mut out = [0; 4];
    for (slot, item) in out.iter_mut().zip(list) {
        *slot = item.as_i64()? as i32;
    }
    Some(out)
}

fn capture(x: i32, y: i32, width: i32, height: i32, file: &str) -> windows::core::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let old = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, width, height, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
        SelectObject(memory, old);
        let saved = copied.and_then(|_| {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let source = factory.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapIgnoreAlpha)?;
            let stream = factory.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
            let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.ok_or_else(windows::core::Error::empty)?;
            frame.Initialize(None)?;
            frame.WriteSource(&source, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()
        });
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = include_str!("../../../skills/marbles/SKILL.md");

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
        ] {
            assert!(SKILL.contains(&format!("\"{section}\"")), "the skill no longer points to \"{section}\"");
            let heading = GUIDE.lines().any(|line| line.trim_start_matches('#').trim() == section && line.starts_with('#'));
            assert!(heading, "GUIDELINES.md has no \"{section}\" heading, which the skill points to");
        }
    }
}
