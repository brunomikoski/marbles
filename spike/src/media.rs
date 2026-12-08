use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use windows::core::{implement, Interface, Ref, Result, BOOL, GUID, PCWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, AudioSessionDisconnectReason, AudioSessionState, AudioSessionStateActive, EDataFlow, ERole,
    IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents, IAudioSessionEvents_Impl, IAudioSessionManager2,
    IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
    MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows_future::{AsyncOperationCompletedHandler, AsyncStatus, IAsyncOperation};

use crate::inbox::Post;
use crate::process;

const SETTLE: Duration = Duration::from_millis(40);
const DRIFT_MS: i64 = 1500;
const ART_LIMIT: u64 = 4 << 20;
const TICKS_PER_MS: i64 = 10_000;
const UNIX_TO_1601_MS: i64 = 11_644_473_600_000;
const RETRY: Duration = Duration::from_secs(30);

struct Counters {
    level: AtomicU32,
    dev_state: AtomicU32,
    dev_added: AtomicU32,
    dev_removed: AtomicU32,
    dev_default: AtomicU32,
    dev_prop: AtomicU32,
    created: AtomicU32,
    cap_name: AtomicU32,
    cap_icon: AtomicU32,
    cap_vol: AtomicU32,
    cap_chan: AtomicU32,
    cap_group: AtomicU32,
    cap_state: AtomicU32,
    cap_disc: AtomicU32,
    winrt_sessions: AtomicU32,
    winrt_current: AtomicU32,
    winrt_props: AtomicU32,
    winrt_playback: AtomicU32,
    winrt_timeline: AtomicU32,
    publish: AtomicU32,
    last_log_ms: AtomicU64,
}

static COUNTS: Counters = Counters {
    level: AtomicU32::new(0),
    dev_state: AtomicU32::new(0),
    dev_added: AtomicU32::new(0),
    dev_removed: AtomicU32::new(0),
    dev_default: AtomicU32::new(0),
    dev_prop: AtomicU32::new(0),
    created: AtomicU32::new(0),
    cap_name: AtomicU32::new(0),
    cap_icon: AtomicU32::new(0),
    cap_vol: AtomicU32::new(0),
    cap_chan: AtomicU32::new(0),
    cap_group: AtomicU32::new(0),
    cap_state: AtomicU32::new(0),
    cap_disc: AtomicU32::new(0),
    winrt_sessions: AtomicU32::new(0),
    winrt_current: AtomicU32::new(0),
    winrt_props: AtomicU32::new(0),
    winrt_playback: AtomicU32::new(0),
    winrt_timeline: AtomicU32::new(0),
    publish: AtomicU32::new(0),
    last_log_ms: AtomicU64::new(0),
};

fn bump(counter: &AtomicU32) {
    counter.fetch_add(1, Ordering::Relaxed);
    let now = wall_ms() as u64;
    let prev = COUNTS.last_log_ms.load(Ordering::Relaxed);
    if now.saturating_sub(prev) >= 10_000 && COUNTS.last_log_ms.compare_exchange(prev, now, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        note!(
            "media wakeups/10s: level={} dev(s/a/r/d/p)={}/{}/{}/{}/{} created={} cap(n/i/v/c/g/s/d)={}/{}/{}/{}/{}/{}/{} winrt(ses/cur/prp/pbk/tml)={}/{}/{}/{}/{} pub={}",
            COUNTS.level.swap(0, Ordering::Relaxed),
            COUNTS.dev_state.swap(0, Ordering::Relaxed),
            COUNTS.dev_added.swap(0, Ordering::Relaxed),
            COUNTS.dev_removed.swap(0, Ordering::Relaxed),
            COUNTS.dev_default.swap(0, Ordering::Relaxed),
            COUNTS.dev_prop.swap(0, Ordering::Relaxed),
            COUNTS.created.swap(0, Ordering::Relaxed),
            COUNTS.cap_name.swap(0, Ordering::Relaxed),
            COUNTS.cap_icon.swap(0, Ordering::Relaxed),
            COUNTS.cap_vol.swap(0, Ordering::Relaxed),
            COUNTS.cap_chan.swap(0, Ordering::Relaxed),
            COUNTS.cap_group.swap(0, Ordering::Relaxed),
            COUNTS.cap_state.swap(0, Ordering::Relaxed),
            COUNTS.cap_disc.swap(0, Ordering::Relaxed),
            COUNTS.winrt_sessions.swap(0, Ordering::Relaxed),
            COUNTS.winrt_current.swap(0, Ordering::Relaxed),
            COUNTS.winrt_props.swap(0, Ordering::Relaxed),
            COUNTS.winrt_playback.swap(0, Ordering::Relaxed),
            COUNTS.winrt_timeline.swap(0, Ordering::Relaxed),
            COUNTS.publish.swap(0, Ordering::Relaxed),
        );
    }
}

pub enum Order {
    Toggle,
    Back,
    Forward,
    Seek(Duration),
    Volume(f32),
    Mute(bool),
}

enum Note {
    Order(Order),
    Changed,
    Track,
    Sessions,
    Device,
    Mics,
}

#[derive(Clone)]
pub struct Remote(Sender<Note>);

impl Remote {
    pub fn send(&self, order: Order) {
        let _ = self.0.send(Note::Order(order));
    }
}

pub struct Listener {
    sender: Sender<Note>,
    receiver: Receiver<Note>,
}

pub fn channel() -> (Remote, Listener) {
    let (sender, receiver) = mpsc::channel();
    (Remote(sender.clone()), Listener { sender, receiver })
}

pub fn watch(listener: Listener, post: Post) {
    std::thread::spawn(move || {
        if let Err(e) = run(listener, &post) {
            note!("media watcher stopped: {e:?}");
        }
    });
}

struct Watched {
    session: Session,
    tokens: [i64; 3],
}

struct Sound {
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

impl Drop for Sound {
    fn drop(&mut self) {
        unsafe {
            let _ = self.volume.UnregisterControlChangeNotify(&self.callback);
        }
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct Level(Sender<Note>);

impl IAudioEndpointVolumeCallback_Impl for Level_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        bump(&COUNTS.level);
        let _ = self.0.send(Note::Changed);
        Ok(())
    }
}

struct Endpoints {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Endpoints {
    fn open(sender: &Sender<Note>) -> Option<Endpoints> {
        let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()? };
        let client: IMMNotificationClient = Devices(sender.clone()).into();
        if let Err(e) = unsafe { enumerator.RegisterEndpointNotificationCallback(&client) } {
            note!("audio device changes not followed: {e:?}");
        }
        Some(Endpoints { enumerator, client })
    }
}

// The audio service keeps a bare pointer to the client and takes no reference of its own, so the client has to
// live until it is unregistered. Dropping it early crashed the dock inside MMDevAPI.dll.
impl Drop for Endpoints {
    fn drop(&mut self) {
        unsafe {
            let _ = self.enumerator.UnregisterEndpointNotificationCallback(&self.client);
        }
    }
}

#[implement(IMMNotificationClient)]
struct Devices(Sender<Note>);

impl IMMNotificationClient_Impl for Devices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        bump(&COUNTS.dev_state);
        let _ = self.0.send(Note::Mics);
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        bump(&COUNTS.dev_added);
        let _ = self.0.send(Note::Mics);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        bump(&COUNTS.dev_removed);
        let _ = self.0.send(Note::Mics);
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        bump(&COUNTS.dev_default);
        if flow == eRender && role == eConsole {
            let _ = self.0.send(Note::Device);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        bump(&COUNTS.dev_prop);
        Ok(())
    }
}

struct Mics {
    managers: Vec<(IAudioSessionManager2, IAudioSessionNotification)>,
    sessions: Vec<(IAudioSessionControl, IAudioSessionEvents)>,
}

impl Drop for Mics {
    fn drop(&mut self) {
        unsafe {
            for (session, events) in &self.sessions {
                let _ = session.UnregisterAudioSessionNotification(events);
            }
            for (manager, created) in &self.managers {
                let _ = manager.UnregisterSessionNotification(created);
            }
        }
    }
}

impl Mics {
    fn caller(&self) -> Option<String> {
        let own = unsafe { GetCurrentProcessId() };
        self.sessions.iter().find_map(|(session, _)| {
            let state = unsafe { session.GetState() }.ok()?;
            if state != AudioSessionStateActive {
                return None;
            }
            let session: IAudioSessionControl2 = session.cast().ok()?;
            if unsafe { session.IsSystemSoundsSession() } == S_OK {
                return None;
            }
            let pid = unsafe { session.GetProcessId() }.ok()?;
            if pid == own {
                return None;
            }
            process::image(pid)
        })
    }
}

#[implement(IAudioSessionNotification)]
struct Created(Sender<Note>);

impl IAudioSessionNotification_Impl for Created_Impl {
    fn OnSessionCreated(&self, _: Ref<'_, IAudioSessionControl>) -> Result<()> {
        bump(&COUNTS.created);
        let _ = self.0.send(Note::Mics);
        Ok(())
    }
}

#[implement(IAudioSessionEvents)]
struct Capture(Sender<Note>);

impl IAudioSessionEvents_Impl for Capture_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        bump(&COUNTS.cap_name);
        Ok(())
    }

    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        bump(&COUNTS.cap_icon);
        Ok(())
    }

    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        bump(&COUNTS.cap_vol);
        Ok(())
    }

    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        bump(&COUNTS.cap_chan);
        Ok(())
    }

    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        bump(&COUNTS.cap_group);
        Ok(())
    }

    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        bump(&COUNTS.cap_state);
        let _ = self.0.send(Note::Changed);
        Ok(())
    }

    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        bump(&COUNTS.cap_disc);
        let _ = self.0.send(Note::Mics);
        Ok(())
    }
}

struct Watcher {
    manager: Option<Manager>,
    asking: Option<IAsyncOperation<Manager>>,
    sender: Sender<Note>,
    devices: Option<Endpoints>,
    watched: Vec<Watched>,
    shown: Option<Session>,
    sound: Option<Sound>,
    posted: Option<Value>,
    art: Option<Vec<u8>>,
    sounding: HashSet<String>,
    stopped: HashMap<String, Instant>,
    mics: Option<Mics>,
}

type Mark = (bool, Option<Instant>, bool);

fn run(listener: Listener, post: &Post) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let sender = listener.sender.clone();
    let devices = Endpoints::open(&sender);
    let mut watcher = Watcher {
        manager: None,
        asking: None,
        sender,
        devices,
        watched: Vec::new(),
        shown: None,
        sound: None,
        posted: None,
        art: None,
        sounding: HashSet::new(),
        stopped: HashMap::new(),
        mics: None,
    };
    let (mut sessions, mut device, mut track, mut mics) = (true, true, true, true);
    loop {
        if sessions {
            watcher.rewatch();
        }
        if device {
            watcher.sound = watcher.open_sound();
        }
        if mics {
            watcher.mics = None;
            watcher.mics = watcher.open_mics();
        }
        watcher.publish(post, track);
        (sessions, device, track, mics) = (false, false, false, false);
        let Some(first) = watcher.wait(&listener.receiver) else {
            return Ok(());
        };
        let mut next = Some(first);
        while let Some(note) = next.take() {
            match note {
                Note::Order(order) => watcher.obey(order),
                Note::Changed => {}
                Note::Track => track = true,
                Note::Sessions => sessions = true,
                Note::Device => device = true,
                Note::Mics => mics = true,
            }
            next = match listener.receiver.recv_timeout(SETTLE) {
                Ok(note) => Some(note),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
        }
        if sessions {
            track = true;
        }
    }
}

impl Watcher {
    fn rewatch(&mut self) {
        for old in self.watched.drain(..) {
            let _ = old.session.RemoveMediaPropertiesChanged(old.tokens[0]);
            let _ = old.session.RemovePlaybackInfoChanged(old.tokens[1]);
            let _ = old.session.RemoveTimelinePropertiesChanged(old.tokens[2]);
        }
        if self.manager.is_none() {
            self.manager = self.connect();
        }
        let Some(manager) = &self.manager else {
            return;
        };
        let Ok(sessions) = manager.GetSessions() else {
            return;
        };
        for session in sessions {
            match listen(&session, &self.sender) {
                Ok(tokens) => self.watched.push(Watched { session, tokens }),
                Err(e) => note!("media session not followed: {e:?}"),
            }
        }
    }

    // Windows' Now Playing Session Manager service can hang for days. A request abandoned on a timeout keeps one of
    // our threads blocked inside it, so there is only ever one request, and its answer wakes the watcher.
    fn connect(&mut self) -> Option<Manager> {
        let Some(asking) = self.asking.take() else {
            self.asking = ask(&self.sender);
            return None;
        };
        if asking.Status().is_ok_and(|status| status == AsyncStatus::Started) {
            self.asking = Some(asking);
            return None;
        }
        let manager = match asking.GetResults() {
            Ok(manager) => manager,
            Err(e) => {
                note!("Windows' media sessions refused: {e:?}");
                return None;
            }
        };
        note!("Windows' media sessions answered");
        if let Err(e) = follow(&manager, &self.sender) {
            note!("media session changes not followed: {e:?}");
        }
        Some(manager)
    }

    fn wait(&self, receiver: &Receiver<Note>) -> Option<Note> {
        if self.manager.is_some() || self.asking.is_some() {
            return receiver.recv().ok();
        }
        match receiver.recv_timeout(RETRY) {
            Ok(note) => Some(note),
            Err(RecvTimeoutError::Timeout) => Some(Note::Sessions),
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }

    fn open_sound(&self) -> Option<Sound> {
        unsafe {
            let device = self.devices.as_ref()?.enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            let callback: IAudioEndpointVolumeCallback = Level(self.sender.clone()).into();
            volume.RegisterControlChangeNotify(&callback).ok()?;
            Some(Sound { volume, callback })
        }
    }

    fn open_mics(&self) -> Option<Mics> {
        let devices = unsafe { self.devices.as_ref()?.enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) }.ok()?;
        let mut mics = Mics { managers: Vec::new(), sessions: Vec::new() };
        for index in 0..unsafe { devices.GetCount() }.unwrap_or(0) {
            let Ok(device) = (unsafe { devices.Item(index) }) else {
                continue;
            };
            let Ok(manager) = (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }) else {
                continue;
            };
            let Ok(sessions) = (unsafe { manager.GetSessionEnumerator() }) else {
                continue;
            };
            let created: IAudioSessionNotification = Created(self.sender.clone()).into();
            if unsafe { manager.RegisterSessionNotification(&created) }.is_ok() {
                mics.managers.push((manager, created));
            }
            for at in 0..unsafe { sessions.GetCount() }.unwrap_or(0) {
                let Ok(session) = (unsafe { sessions.GetSession(at) }) else {
                    continue;
                };
                let events: IAudioSessionEvents = Capture(self.sender.clone()).into();
                if unsafe { session.RegisterAudioSessionNotification(&events) }.is_ok() {
                    mics.sessions.push((session, events));
                }
            }
        }
        Some(mics)
    }

    fn observe(&mut self, at: Instant) {
        for watched in &self.watched {
            let id = source(&watched.session);
            if playing(&watched.session) {
                self.sounding.insert(id);
                continue;
            }
            if self.sounding.remove(&id) {
                self.stopped.insert(id, at);
            }
        }
    }

    fn pick(&self) -> Option<Session> {
        let current = self.manager.as_ref().and_then(|manager| manager.GetCurrentSession().ok());
        if current.as_ref().is_some_and(playing) {
            return current;
        }
        let current = current.as_ref().map(source);
        let marks: Vec<Mark> = self
            .watched
            .iter()
            .map(|w| {
                let id = source(&w.session);
                (playing(&w.session), self.stopped.get(&id).copied(), current.as_ref() == Some(&id))
            })
            .collect();
        latest(&marks).map(|index| self.watched[index].session.clone())
    }

    fn publish(&mut self, post: &Post, track: bool) {
        bump(&COUNTS.publish);
        self.observe(Instant::now());
        self.shown = self.pick();
        let mut now = read(self.shown.as_ref(), self.sound.as_ref());
        if let Some(call) = self.mics.as_ref().and_then(Mics::caller) {
            now["call"] = json!(call);
        }
        if self.manager.is_none() {
            now["blind"] = json!(true);
        }
        let moved = self.posted.as_ref().is_none_or(|before| song(before) != song(&now));
        if track || moved {
            let art = self.shown.as_ref().and_then(art).unwrap_or_default();
            if self.art.as_ref() != Some(&art) {
                post.send("media", "art", art.clone());
                self.art = Some(art);
            }
        }
        if self.posted.as_ref().is_some_and(|before| same(before, &now)) {
            return;
        }
        post.send("media", "now", aged(&now, wall_ms()).to_string().into_bytes());
        self.posted = Some(now);
    }

    fn obey(&mut self, order: Order) {
        let shown = self.shown.as_ref();
        let sent = match order {
            Order::Toggle => shown.map(|s| s.TryTogglePlayPauseAsync().map(drop)),
            Order::Back => shown.map(|s| s.TrySkipPreviousAsync().map(drop)),
            Order::Forward => shown.map(|s| s.TrySkipNextAsync().map(drop)),
            Order::Seek(at) => shown.map(|s| s.TryChangePlaybackPositionAsync(ticks(at)).map(drop)),
            Order::Volume(level) => self.sound.as_ref().map(|sound| unsafe {
                if level > 0.0 {
                    let _ = sound.volume.SetMute(false, std::ptr::null());
                }
                sound.volume.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())
            }),
            Order::Mute(on) => self.sound.as_ref().map(|sound| unsafe { sound.volume.SetMute(on, std::ptr::null()) }),
        };
        if let Some(Err(e)) = sent {
            note!("media order failed: {e:?}");
        }
    }
}

fn ask(sender: &Sender<Note>) -> Option<IAsyncOperation<Manager>> {
    note!("asking Windows for its media sessions");
    let asking = match Manager::RequestAsync() {
        Ok(asking) => asking,
        Err(e) => {
            note!("Windows' media sessions refused: {e:?}");
            return None;
        }
    };
    let wake = sender.clone();
    let answered = asking.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = wake.send(Note::Sessions);
        Ok(())
    }));
    if let Err(e) = answered {
        note!("Windows' media sessions refused: {e:?}");
        return None;
    }
    Some(asking)
}

fn follow(manager: &Manager, sender: &Sender<Note>) -> Result<()> {
    let wake = sender.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        bump(&COUNTS.winrt_sessions);
        let _ = wake.send(Note::Sessions);
        Ok(())
    }))?;
    let wake = sender.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        bump(&COUNTS.winrt_current);
        let _ = wake.send(Note::Sessions);
        Ok(())
    }))?;
    Ok(())
}

fn listen(session: &Session, sender: &Sender<Note>) -> Result<[i64; 3]> {
    let (track, info, line) = (sender.clone(), sender.clone(), sender.clone());
    Ok([
        session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            bump(&COUNTS.winrt_props);
            let _ = track.send(Note::Track);
            Ok(())
        }))?,
        session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            bump(&COUNTS.winrt_playback);
            let _ = info.send(Note::Changed);
            Ok(())
        }))?,
        session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            bump(&COUNTS.winrt_timeline);
            let _ = line.send(Note::Changed);
            Ok(())
        }))?,
    ])
}

fn playing(session: &Session) -> bool {
    session.GetPlaybackInfo().and_then(|info| info.PlaybackStatus()).is_ok_and(|status| status == Playback::Playing)
}

fn latest(marks: &[Mark]) -> Option<usize> {
    (0..marks.len()).max_by_key(|&index| marks[index])
}

fn song(value: &Value) -> [&Value; 3] {
    [&value["app"], &value["title"], &value["artist"]]
}

fn source(session: &Session) -> String {
    session.SourceAppUserModelId().map(|id| id.to_string()).unwrap_or_default()
}

fn ticks(at: Duration) -> i64 {
    at.as_millis() as i64 * TICKS_PER_MS
}

fn read(session: Option<&Session>, sound: Option<&Sound>) -> Value {
    let mut now = json!({});
    if let Some(sound) = sound {
        unsafe {
            if let (Ok(level), Ok(muted)) = (sound.volume.GetMasterVolumeLevelScalar(), sound.volume.GetMute()) {
                now["volume"] = json!((level * 100.0).round() / 100.0);
                now["muted"] = json!(muted.as_bool());
            }
        }
    }
    let Some(session) = session else {
        return now;
    };
    now["app"] = json!(source(session));
    if let Ok(props) = session.TryGetMediaPropertiesAsync().and_then(|op| op.get()) {
        now["title"] = json!(props.Title().map(|t| t.to_string()).unwrap_or_default());
        now["artist"] = json!(props.Artist().map(|t| t.to_string()).unwrap_or_default());
        now["album"] = json!(props.AlbumTitle().map(|t| t.to_string()).unwrap_or_default());
    }
    if let Ok(info) = session.GetPlaybackInfo() {
        now["playing"] = json!(info.PlaybackStatus().is_ok_and(|status| status == Playback::Playing));
        if let Ok(controls) = info.Controls() {
            now["back"] = json!(controls.IsPreviousEnabled().unwrap_or(false));
            now["forward"] = json!(controls.IsNextEnabled().unwrap_or(false));
            let toggle = controls.IsPlayPauseToggleEnabled().unwrap_or(false)
                || controls.IsPlayEnabled().unwrap_or(false)
                || controls.IsPauseEnabled().unwrap_or(false);
            now["toggle"] = json!(toggle);
            now["seek"] = json!(controls.IsPlaybackPositionEnabled().unwrap_or(false));
        }
    }
    if let Ok(line) = session.GetTimelineProperties() {
        let span = |t: windows::Foundation::TimeSpan| t.Duration / TICKS_PER_MS;
        let start = line.StartTime().map(span).unwrap_or(0);
        let end = line.EndTime().map(span).unwrap_or(0);
        let position = line.Position().map(span).unwrap_or(0);
        let updated = line.LastUpdatedTime().map(|t| t.UniversalTime / TICKS_PER_MS).unwrap_or(0);
        if end > start && updated > 0 {
            now["length"] = json!(end - start);
            now["position"] = json!((position - start).clamp(0, end - start));
            now["updated"] = json!(updated);
        }
    }
    now
}

fn wall_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    since.as_millis() as i64 + UNIX_TO_1601_MS
}

fn art(session: &Session) -> Option<Vec<u8>> {
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > ART_LIMIT {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.get().ok()?;
    let mut bytes = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

fn aged(now: &Value, wall: i64) -> Value {
    let mut sent = now.clone();
    let Some(map) = sent.as_object_mut() else {
        return sent;
    };
    if let Some(updated) = map.remove("updated").and_then(|updated| updated.as_i64()) {
        map.insert("age".into(), json!((wall - updated).max(0)));
    }
    sent
}

fn same(before: &Value, now: &Value) -> bool {
    let steady = |value: &Value| {
        let mut value = value.clone();
        if let Some(map) = value.as_object_mut() {
            map.remove("position");
            map.remove("updated");
        }
        value
    };
    if steady(before) != steady(now) {
        return false;
    }
    let at = |value: &Value| value["position"].as_i64().zip(value["updated"].as_i64());
    let (Some((was, was_updated)), Some((is, updated))) = (at(before), at(now)) else {
        return at(before).is_none() && at(now).is_none();
    };
    if now["playing"].as_bool() != Some(true) {
        return was == is;
    }
    ((was_updated - was) - (updated - is)).abs() < DRIFT_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_that_kept_pace_with_the_clock_is_not_posted_again() {
        let before = json!({ "title": "Song", "playing": true, "position": 10_000, "updated": 50_000 });
        let same_report = json!({ "title": "Song", "playing": true, "position": 10_000, "updated": 50_000 });
        let fresh = json!({ "title": "Song", "playing": true, "position": 13_000, "updated": 53_000 });
        assert!(same(&before, &same_report));
        assert!(same(&before, &fresh));
    }

    #[test]
    fn a_seek_a_pause_or_a_new_song_is_posted() {
        let before = json!({ "title": "Song", "playing": true, "position": 10_000, "updated": 50_000 });
        let seeked = json!({ "title": "Song", "playing": true, "position": 60_000, "updated": 52_000 });
        let paused = json!({ "title": "Song", "playing": false, "position": 10_000, "updated": 50_000 });
        let next = json!({ "title": "Other", "playing": true, "position": 0, "updated": 50_000 });
        assert!(!same(&before, &seeked));
        assert!(!same(&before, &paused));
        assert!(!same(&before, &next));
    }

    #[test]
    fn the_dock_hears_how_old_the_position_is() {
        let now = json!({ "title": "Song", "position": 10_000, "updated": 50_000 });
        let sent = aged(&now, 52_500);
        assert_eq!(sent["age"], 2_500);
        assert!(sent.get("updated").is_none());
    }

    #[test]
    fn the_device_listener_stays_alive_until_it_is_unregistered() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let (sender, _receiver) = mpsc::channel();
        let Some(endpoints) = Endpoints::open(&sender) else {
            return;
        };
        let (enumerator, client) = (endpoints.enumerator.clone(), endpoints.client.clone());
        let raw = windows::core::Interface::as_raw(&client);
        let release = windows::core::Interface::vtable(&client).base__.Release;
        let add = windows::core::Interface::vtable(&client).base__.AddRef;
        let held = unsafe {
            add(raw);
            release(raw)
        };
        assert_eq!(held, 2, "the listener holds its own reference while Windows may call it");
        drop(endpoints);
        let again = unsafe { enumerator.UnregisterEndpointNotificationCallback(&client) };
        assert!(again.is_err(), "dropping the listener unregisters it");
    }

    fn watcher(asking: IAsyncOperation<Manager>) -> Watcher {
        let (sender, _) = mpsc::channel();
        Watcher {
            manager: None,
            asking: Some(asking),
            sender,
            devices: None,
            watched: Vec::new(),
            shown: None,
            sound: None,
            posted: None,
            art: None,
            sounding: HashSet::new(),
            stopped: HashMap::new(),
            mics: None,
        }
    }

    #[test]
    fn a_request_windows_has_not_answered_is_never_sent_twice() {
        let (release, hold) = mpsc::channel::<()>();
        let pending = IAsyncOperation::<Manager>::spawn(move || {
            let _ = hold.recv();
            Err(windows::Win32::Foundation::E_FAIL.into())
        });
        let mut watcher = watcher(pending.clone());
        assert!(watcher.connect().is_none());
        assert!(watcher.connect().is_none());
        assert_eq!(watcher.asking.as_ref(), Some(&pending), "each abandoned request keeps a thread blocked in Windows");
        drop(release);
    }

    #[test]
    fn a_refused_request_is_let_go() {
        let mut watcher = watcher(IAsyncOperation::ready(Err(windows::Win32::Foundation::E_FAIL.into())));
        assert!(watcher.connect().is_none());
        assert!(watcher.asking.is_none());
    }

    #[test]
    fn with_nothing_playing_the_one_paused_last_is_shown() {
        let at = Instant::now();
        let later = at + Duration::from_secs(60);
        assert_eq!(latest(&[(false, Some(at), true), (false, Some(later), false), (false, None, false)]), Some(1));
        assert_eq!(latest(&[]), None);
    }

    #[test]
    fn a_playing_session_beats_one_paused_later() {
        let at = Instant::now();
        assert_eq!(latest(&[(false, Some(at), true), (true, None, false)]), Some(1));
    }

    #[test]
    fn with_no_pause_seen_yet_windows_current_session_is_shown() {
        assert_eq!(latest(&[(false, None, false), (false, None, true), (false, None, false)]), Some(1));
    }

    #[test]
    fn another_song_or_app_counts_as_a_move() {
        let before = json!({ "app": "Chrome", "title": "Video", "artist": "Channel", "playing": false });
        let resumed = json!({ "app": "Chrome", "title": "Video", "artist": "Channel", "playing": true });
        let other = json!({ "app": "Chrome", "title": "Call", "artist": "Channel" });
        assert_eq!(song(&before), song(&resumed));
        assert_ne!(song(&before), song(&other));
    }

    #[test]
    fn a_call_starting_or_ending_is_posted() {
        let before = json!({ "volume": 0.4, "muted": false });
        let calling = json!({ "volume": 0.4, "muted": false, "call": "chrome.exe" });
        assert!(!same(&before, &calling));
        assert!(!same(&calling, &before));
    }

    #[test]
    fn a_volume_change_is_posted() {
        let before = json!({ "volume": 0.4, "muted": false });
        assert!(!same(&before, &json!({ "volume": 0.5, "muted": false })));
        assert!(same(&before, &json!({ "volume": 0.4, "muted": false })));
    }
}
