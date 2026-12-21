use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::draw::{Rgba, Symbol};
use crate::inbox::Reply;
use crate::media::{Order, Remote};
use crate::settings::{self, Field, Kind};
use crate::status::{Action, Button, Glyph, Integration, Item, Part, Player, Section, Status, Timeline, Tone};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const WHEEL_STEP: f32 = 0.02;
const LINGER: Duration = Duration::from_secs(30);
const NOTHING: &str = "Nothing playing";
const HINT: &str = "Play music or a video in any app";
const BLIND: &str = "Can't see what's playing";
const BLIND_HINT: &str = "Windows media controls are unavailable";
const CALL: &str = "On a call";
const MIC_ON: &str = "Your microphone is on";
const APPS: [(&str, &str); 25] = [
    ("spotify", "Spotify"),
    ("msedge", "Edge"),
    ("chrome", "Chrome"),
    ("firefox", "Firefox"),
    ("308046b0af4a39cb", "Firefox"),
    ("opera", "Opera"),
    ("brave", "Brave"),
    ("vivaldi", "Vivaldi"),
    ("zunemusic", "Media Player"),
    ("zunevideo", "Films & TV"),
    ("applemusic", "Apple Music"),
    ("itunes", "iTunes"),
    ("vlc", "VLC"),
    ("tidal", "TIDAL"),
    ("deezer", "Deezer"),
    ("musicbee", "MusicBee"),
    ("foobar2000", "foobar2000"),
    ("aimp", "AIMP"),
    ("teams", "Teams"),
    ("zoom", "Zoom"),
    ("discord", "Discord"),
    ("slack", "Slack"),
    ("webex", "Webex"),
    ("skype", "Skype"),
    ("whatsapp", "WhatsApp"),
];
const BROWSERS: [&str; 6] = ["Edge", "Chrome", "Firefox", "Opera", "Brave", "Vivaldi"];

#[derive(Clone, Default, PartialEq, Debug)]
struct Now {
    app: String,
    title: String,
    artist: String,
    album: String,
    playing: bool,
    back: bool,
    toggle: bool,
    forward: bool,
    seek: bool,
    timeline: Option<Timeline>,
    paused: Option<Instant>,
}

impl Now {
    fn rested(&self, at: Instant) -> bool {
        self.paused.is_some_and(|since| at.saturating_duration_since(since) >= LINGER)
    }

    fn video(&self) -> bool {
        if !BROWSERS.contains(&self.app.as_str()) {
            return false;
        }
        self.album.is_empty()
    }

    fn buttons(&self) -> Option<Part> {
        if !self.back && !self.toggle && !self.forward {
            return None;
        }
        if self.video() {
            return None;
        }
        let toggle = match self.playing {
            true => Symbol::Pause,
            false => Symbol::Play,
        };
        Some(Part::Buttons(vec![
            Button::new("back", Symbol::Previous, self.back),
            Button::new("toggle", toggle, self.toggle),
            Button::new("forward", Symbol::Next, self.forward),
        ]))
    }
}

pub struct Media {
    remote: Option<Remote>,
    now: Option<Now>,
    art: Option<Arc<[u8]>>,
    volume: Option<f32>,
    muted: bool,
    call: Option<String>,
    meeting: Option<String>,
    blind: bool,
    buttons: bool,
}

impl Media {
    pub fn new(remote: Option<Remote>) -> Self {
        Self { remote, now: None, art: None, volume: None, muted: false, call: None, meeting: None, blind: false, buttons: true }
    }

    fn send(&self, order: Order) {
        if let Some(remote) = &self.remote {
            remote.send(order);
        }
    }

    fn take(&mut self, body: &Value, at: Instant) {
        self.volume = body["volume"].as_f64().map(|level| level.clamp(0.0, 1.0) as f32);
        self.muted = body["muted"].as_bool().unwrap_or(false);
        self.call = body["call"].as_str().filter(|call| !call.trim().is_empty()).map(app_name);
        self.blind = body["blind"].as_bool().unwrap_or(false);
        let app = text(body, "app");
        if app.is_empty() {
            self.now = None;
            self.art = None;
            return;
        }
        let timeline = match (body["position"].as_u64(), body["length"].as_u64()) {
            (Some(position), Some(length)) if length > 0 => {
                let age = Duration::from_millis(body["age"].as_u64().unwrap_or(0));
                Some(Timeline {
                    position: Duration::from_millis(position.min(length)),
                    length: Duration::from_millis(length),
                    since: at.checked_sub(age).unwrap_or(at),
                })
            }
            _ => None,
        };
        let flag = |key: &str| body[key].as_bool().unwrap_or(false);
        let (app, title, artist, playing) = (app_name(&app), text(body, "title"), text(body, "artist"), flag("playing"));
        let album = text(body, "album");
        let before = self.now.as_ref().filter(|now| now.app == app && now.title == title && now.artist == artist && now.album == album);
        if before.is_none() {
            self.art = None;
        }
        let paused = match (playing, before) {
            (true, _) => None,
            (false, Some(before)) if before.playing => Some(at),
            (false, Some(before)) => before.paused,
            (false, None) => {
                let ago = Duration::from_millis(body["age"].as_u64().unwrap_or(0)).min(LINGER);
                Some(at.checked_sub(ago).unwrap_or(at))
            }
        };
        self.now = Some(Now {
            app,
            title,
            artist,
            album,
            playing,
            back: flag("back"),
            toggle: flag("toggle"),
            forward: flag("forward"),
            seek: flag("seek"),
            timeline,
            paused,
        });
    }

    fn set_volume(&mut self, level: f32) {
        let level = (level * 100.0).round().clamp(0.0, 100.0) / 100.0;
        self.volume = Some(level);
        if level > 0.0 {
            self.muted = false;
        }
        self.send(Order::Volume(level));
    }

    fn control(&mut self, key: &str, value: Option<f32>, at: Instant) -> bool {
        match (key, value) {
            ("volume", Some(level)) => self.set_volume(level),
            ("wheel", Some(steps)) => {
                let Some(level) = self.volume else {
                    return false;
                };
                self.set_volume(level + steps * WHEEL_STEP);
            }
            ("mute", _) => {
                if self.volume.is_none() {
                    return false;
                }
                self.muted = !self.muted;
                self.send(Order::Mute(self.muted));
            }
            ("toggle", _) => {
                let Some(now) = self.now.as_mut().filter(|now| now.toggle) else {
                    return false;
                };
                if let Some(line) = &mut now.timeline {
                    line.position = line.at(at, now.playing);
                    line.since = at;
                }
                now.playing = !now.playing;
                now.paused = match now.playing {
                    true => None,
                    false => Some(at),
                };
                self.send(Order::Toggle);
            }
            ("back", _) => {
                if !self.now.as_ref().is_some_and(|now| now.back) {
                    return false;
                }
                self.send(Order::Back);
            }
            ("forward", _) => {
                if !self.now.as_ref().is_some_and(|now| now.forward) {
                    return false;
                }
                self.send(Order::Forward);
            }
            ("seek", Some(fraction)) => {
                let Some(now) = self.now.as_mut().filter(|now| now.seek) else {
                    return false;
                };
                let Some(line) = &mut now.timeline else {
                    return false;
                };
                line.position = line.length.mul_f32(fraction.clamp(0.0, 1.0));
                line.since = at;
                let to = line.position;
                self.send(Order::Seek(to));
            }
            _ => return false,
        }
        true
    }
}

fn text(body: &Value, key: &str) -> String {
    body[key].as_str().unwrap_or_default().trim().to_string()
}

pub fn app_name(id: &str) -> String {
    let lower = id.to_lowercase();
    if let Some((_, name)) = APPS.iter().find(|(needle, _)| lower.contains(needle)) {
        return name.to_string();
    }
    let base = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let base = base.split('!').next().unwrap_or(base);
    let base = base.split('_').next().unwrap_or(base);
    let exe = base.len() > 4 && base.get(base.len() - 4..).is_some_and(|tail| tail.eq_ignore_ascii_case(".exe"));
    let base = match exe {
        true => &base[..base.len() - 4],
        false => base,
    };
    base.rsplit('.').next().unwrap_or(base).to_string()
}

impl Integration for Media {
    fn id(&self) -> &str {
        "media"
    }

    fn title(&self) -> &str {
        "Now playing"
    }

    fn summary(&self) -> &str {
        "Playback, speaker volume and active calls"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        match path {
            "now" => match serde_json::from_slice::<Value>(body) {
                Ok(value) if value.is_object() => {
                    self.take(&value, now);
                    reply.send("ok".into());
                }
                _ => reply.send(json!({ "error": "send the now-playing state as a JSON object" }).to_string()),
            },
            "art" => {
                self.art = match body.is_empty() {
                    true => None,
                    false => Some(Arc::from(body)),
                };
                reply.send("ok".into());
            }
            _ => reply.send(json!({ "error": format!("unknown media route \"{path}\"") }).to_string()),
        }
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        Vec::new()
    }

    fn sections(&self, _: Instant) -> Vec<Section> {
        let (title, artist) = match self.blind {
            true => (BLIND, BLIND_HINT),
            false => (NOTHING, HINT),
        };
        let mut player = Player {
            owner: String::new(),
            title: title.into(),
            artist: artist.into(),
            art: None,
            playing: false,
            back: false,
            toggle: false,
            forward: false,
            seek: false,
            timeline: None,
            volume: self.volume,
            muted: self.muted,
            call: false,
        };
        if self.call.is_some() {
            (player.title, player.artist) = match &self.meeting {
                Some(meeting) => (meeting.clone(), CALL.into()),
                None => (CALL.into(), MIC_ON.into()),
            };
            player.call = true;
            return vec![Section::Player(Box::new(player))];
        }
        if let Some(now) = &self.now {
            player.title = match now.title.is_empty() {
                true => now.app.clone(),
                false => now.title.clone(),
            };
            player.artist = match (now.artist.is_empty(), now.playing) {
                (true, true) => "Playing".into(),
                (true, false) => "Paused".into(),
                (false, _) => now.artist.clone(),
            };
            player.art = self.art.clone();
            player.playing = now.playing;
            player.back = now.back;
            player.toggle = now.toggle;
            player.forward = now.forward;
            player.seek = now.seek && now.timeline.is_some();
            player.timeline = now.timeline;
        }
        vec![Section::Player(Box::new(player))]
    }

    fn idle(&self, at: Instant) -> Status {
        if let Some(call) = &self.call {
            let parts = match &self.meeting {
                Some(meeting) => vec![Part::Title(meeting.clone()), Part::Detail(CALL.into())],
                None => vec![Part::Title(CALL.into()), Part::Detail(call.clone())],
            };
            return Status::new(Tone::Calm, [vec![Part::Glyph(Glyph::Mic, INK)], parts].concat());
        }
        let glyph = Part::Glyph(Glyph::Music, INK);
        let Some(now) = &self.now else {
            return Status::new(Tone::Calm, vec![glyph]);
        };
        let mut parts = vec![glyph];
        if self.buttons {
            parts.extend(now.buttons());
        }
        if now.rested(at) {
            return Status::new(Tone::Calm, parts);
        }
        let title = match now.title.is_empty() {
            true => now.app.clone(),
            false => now.title.clone(),
        };
        let detail = match (now.playing, now.artist.is_empty()) {
            (false, _) => "Paused".to_string(),
            (true, true) if now.title.is_empty() => "Playing".into(),
            (true, true) => now.app.clone(),
            (true, false) => now.artist.clone(),
        };
        parts.extend([Part::Title(title), Part::Detail(detail)]);
        Status::new(Tone::Calm, parts)
    }

    fn header(&self, _: Instant) -> Vec<Part> {
        if let Some(call) = &self.call {
            return vec![Part::Detail(call.clone())];
        }
        match &self.now {
            Some(now) if now.title.is_empty() => Vec::new(),
            Some(now) if !now.playing && !now.artist.is_empty() => vec![Part::Detail(format!("{} · Paused", now.app))],
            Some(now) => vec![Part::Detail(now.app.clone())],
            None => Vec::new(),
        }
    }

    fn open(&mut self, key: &str, now: Instant) -> Action {
        self.control(key, None, now);
        Action::None
    }

    fn press(&mut self, key: &str, value: Option<f32>, now: Instant) {
        if !self.control(key, value, now) {
            note!("media: nothing to do for {key}");
        }
    }

    fn hear_meeting(&mut self, meeting: Option<&str>) {
        self.meeting = meeting.map(str::to_string);
    }

    fn wake(&self, at: Instant) -> Option<Duration> {
        let since = self.now.as_ref()?.paused?;
        (since + LINGER).checked_duration_since(at).filter(|left| !left.is_zero())
    }

    fn widget(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field::new("buttons", "Music controls on the taskbar", Kind::Toggle)
            .with_description("Play, pause and skip tracks. Browser videos keep their controls in the card.")]
    }

    fn settings(&self) -> Value {
        json!({ "buttons": self.buttons })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "buttons" => self.buttons = settings::toggle(value)?,
            _ => return Err(format!("Now playing has no setting \"{key}\"")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox;
    use crate::media;

    fn post(media: &mut Media, path: &str, body: Value, at: Instant) -> String {
        let (reply, answer) = inbox::reply();
        media.receive(path, body.to_string().as_bytes(), reply, at);
        answer.recv().unwrap()
    }

    fn song() -> Value {
        json!({
            "app": "Spotify.exe", "title": "Teardrop", "artist": "Massive Attack", "playing": true,
            "back": true, "forward": true, "toggle": true, "seek": true,
            "position": 30_000, "length": 330_000, "age": 2_000, "volume": 0.62, "muted": false
        })
    }

    fn shown(media: &Media, at: Instant) -> Vec<Part> {
        media.idle(at).parts.into_iter().filter(|part| !matches!(part, Part::Buttons(_))).collect()
    }

    fn player(media: &Media, at: Instant) -> Player {
        let Section::Player(player) = media.sections(at).remove(0) else {
            panic!("the media card is a player");
        };
        *player
    }

    #[test]
    fn nothing_playing_rests_on_the_note_and_keeps_the_volume() {
        let mut media = Media::new(None);
        let at = Instant::now();
        assert_eq!(post(&mut media, "now", json!({ "volume": 0.3, "muted": false }), at), "ok");
        assert_eq!(media.idle(at).parts, [Part::Glyph(Glyph::Music, INK)]);
        let player = player(&media, at);
        assert_eq!(player.title, NOTHING);
        assert!(!player.toggle && !player.back && !player.forward);
        assert_eq!(player.volume, Some(0.3));
    }

    #[test]
    fn when_windows_stops_sharing_what_plays_the_card_says_so_and_keeps_the_volume() {
        let mut media = Media::new(None);
        let at = Instant::now();
        post(&mut media, "now", json!({ "volume": 0.3, "muted": false, "blind": true }), at);
        assert_eq!(media.idle(at).parts, [Part::Glyph(Glyph::Music, INK)]);
        let card = player(&media, at);
        assert_eq!((card.title.as_str(), card.artist.as_str()), (BLIND, BLIND_HINT));
        assert!(!card.toggle && !card.back && !card.forward);
        assert_eq!(card.volume, Some(0.3));
        post(&mut media, "now", song(), at);
        assert_eq!(player(&media, at).title, "Teardrop", "the song shows once Windows answers again");
    }

    #[test]
    fn a_song_shows_its_title_and_artist_and_its_app_in_the_header() {
        let mut media = Media::new(None);
        let at = Instant::now();
        post(&mut media, "now", song(), at);
        let parts = shown(&media, at);
        assert_eq!(parts[1], Part::Title("Teardrop".into()));
        assert_eq!(parts[2], Part::Detail("Massive Attack".into()));
        assert_eq!(media.header(at), [Part::Detail("Spotify".into())]);
        let player = player(&media, at);
        assert_eq!(player.timeline.unwrap().at(at, true), Duration::from_secs(32));
    }

    #[test]
    fn a_paused_song_says_paused_and_its_time_stands_still() {
        let mut media = Media::new(None);
        let at = Instant::now();
        let mut paused = song();
        paused["playing"] = json!(false);
        post(&mut media, "now", paused, at);
        assert_eq!(shown(&media, at)[2], Part::Detail("Paused".into()));
        let line = player(&media, at).timeline.unwrap();
        assert_eq!(line.at(at + Duration::from_secs(9), false), Duration::from_secs(30));
    }

    #[test]
    fn a_pause_shows_for_half_a_minute_then_rests_on_the_note() {
        let mut media = Media::new(None);
        let at = Instant::now();
        post(&mut media, "now", song(), at);
        assert_eq!(media.wake(at), None);
        let mut paused = song();
        paused["playing"] = json!(false);
        paused["age"] = json!(900_000);
        let later = at + Duration::from_secs(5);
        post(&mut media, "now", paused, later);
        assert_eq!(shown(&media, later)[2], Part::Detail("Paused".into()));
        assert_eq!(media.wake(later), Some(LINGER));
        let rested = later + LINGER;
        assert_eq!(shown(&media, rested), [Part::Glyph(Glyph::Music, INK)]);
        assert_eq!(media.wake(rested), None);
        let player = player(&media, rested);
        assert_eq!(player.title, "Teardrop");
        assert!(player.toggle && !player.playing);
    }

    #[test]
    fn a_song_paused_long_ago_rests_on_the_note_at_once() {
        let mut media = Media::new(None);
        let at = Instant::now() + LINGER;
        let mut old = song();
        old["playing"] = json!(false);
        old["age"] = json!(900_000);
        post(&mut media, "now", old, at);
        assert_eq!(shown(&media, at), [Part::Glyph(Glyph::Music, INK)]);
        assert_eq!(player(&media, at).title, "Teardrop");
    }

    #[test]
    fn pausing_from_the_card_starts_the_wait_and_the_watcher_keeps_it() {
        let (remote, _listener) = media::channel();
        let mut media = Media::new(Some(remote));
        let at = Instant::now();
        post(&mut media, "now", song(), at);
        media.press("toggle", None, at);
        let mut paused = song();
        paused["playing"] = json!(false);
        post(&mut media, "now", paused, at + Duration::from_secs(20));
        assert_eq!(media.wake(at + Duration::from_secs(20)), Some(Duration::from_secs(10)));
        assert_eq!(shown(&media, at + LINGER), [Part::Glyph(Glyph::Music, INK)]);
    }

    #[test]
    fn a_call_takes_the_marble_and_names_its_app() {
        let mut media = Media::new(None);
        let at = Instant::now();
        let mut calling = song();
        calling["call"] = json!("chrome.exe");
        post(&mut media, "now", calling, at);
        let parts = media.idle(at).parts;
        assert_eq!(parts[0], Part::Glyph(Glyph::Mic, INK));
        assert_eq!(parts[1..], [Part::Title(CALL.into()), Part::Detail("Chrome".into())]);
        let card = player(&media, at);
        assert!(card.call);
        assert_eq!((card.title.as_str(), card.artist.as_str()), (CALL, MIC_ON));
        assert!(!card.toggle && !card.back && !card.forward && card.art.is_none() && card.timeline.is_none());
        assert_eq!(card.volume, Some(0.62), "the speaker volume stays in reach");
        assert_eq!(media.header(at), [Part::Detail("Chrome".into())]);
        post(&mut media, "now", song(), at);
        assert_eq!(shown(&media, at)[1], Part::Title("Teardrop".into()), "the song comes back when the call ends");
        assert_eq!(player(&media, at).title, "Teardrop");
    }

    #[test]
    fn a_call_during_a_meeting_is_named_after_the_meeting() {
        let mut media = Media::new(None);
        let at = Instant::now();
        post(&mut media, "now", json!({ "call": "ms-teams.exe" }), at);
        media.hear_meeting(Some("Standup"));
        assert_eq!(media.idle(at).parts[1..], [Part::Title("Standup".into()), Part::Detail(CALL.into())]);
        let card = player(&media, at);
        assert_eq!((card.title.as_str(), card.artist.as_str()), ("Standup", CALL));
        media.hear_meeting(None);
        assert_eq!(media.idle(at).parts[2], Part::Detail("Teams".into()));
    }

    #[test]
    fn a_video_without_a_title_is_named_after_its_app() {
        let mut media = Media::new(None);
        let at = Instant::now();
        post(&mut media, "now", json!({ "app": "MSEdge", "playing": true }), at);
        assert_eq!(media.idle(at).parts[1], Part::Title("Edge".into()));
        assert_eq!(player(&media, at).title, "Edge");
        assert_ne!(player(&media, at).artist, "Edge");
        assert_ne!(media.idle(at).parts[2], Part::Detail("Edge".into()));
    }

    #[test]
    fn controls_reach_the_watcher_and_show_at_once() {
        let (remote, _listener) = media::channel();
        let mut media = Media::new(Some(remote));
        let at = Instant::now();
        post(&mut media, "now", song(), at);
        media.press("toggle", None, at);
        assert!(!player(&media, at).playing);
        media.press("volume", Some(0.25), at);
        assert_eq!(player(&media, at).volume, Some(0.25));
        media.press("wheel", Some(-2.0), at);
        assert_eq!(player(&media, at).volume, Some(0.21));
        media.press("seek", Some(0.5), at);
        assert_eq!(player(&media, at).timeline.unwrap().at(at, false), Duration::from_secs(165));
        media.press("mute", None, at);
        assert!(player(&media, at).muted);
    }

    #[test]
    fn a_disabled_control_does_nothing() {
        let mut media = Media::new(None);
        let at = Instant::now();
        let mut single = song();
        single["forward"] = json!(false);
        post(&mut media, "now", single, at);
        assert!(!media.control("forward", None, at));
        assert!(media.control("back", None, at));
    }

    #[test]
    fn art_comes_and_goes() {
        let mut media = Media::new(None);
        let at = Instant::now();
        post(&mut media, "now", song(), at);
        let (reply, answer) = inbox::reply();
        media.receive("art", &[1, 2, 3], reply, at);
        assert_eq!(answer.recv().unwrap(), "ok");
        assert_eq!(player(&media, at).art.as_deref(), Some(&[1u8, 2, 3][..]));
        let mut update = song();
        update["playing"] = json!(false);
        post(&mut media, "now", update.clone(), at);
        assert!(player(&media, at).art.is_some());
        update["title"] = json!("Other track");
        post(&mut media, "now", update, at);
        assert!(player(&media, at).art.is_none());
        let (reply, _) = inbox::reply();
        media.receive("art", &[4, 5], reply, at);
        assert_eq!(player(&media, at).art.as_deref(), Some(&[4u8, 5][..]));
        let (reply, _) = inbox::reply();
        media.receive("art", &[], reply, at);
        assert!(player(&media, at).art.is_none());
    }

    fn buttons(media: &Media, at: Instant) -> Vec<Button> {
        let found = media.idle(at).parts.into_iter().find_map(|part| match part {
            Part::Buttons(buttons) => Some(buttons),
            _ => None,
        });
        found.unwrap_or_default()
    }

    #[test]
    fn buttons_show_on_the_marble_until_turned_off() {
        let mut media = Media::new(None);
        let at = Instant::now();
        post(&mut media, "now", song(), at);
        assert_eq!(media.settings(), json!({ "buttons": true }));
        let parts = media.idle(at).parts;
        assert_eq!(parts[0], Part::Glyph(Glyph::Music, INK), "the note stays first, so a round marble is still the note");
        assert_eq!(parts[2..], [Part::Title("Teardrop".into()), Part::Detail("Massive Attack".into())]);
        let keys: Vec<(String, Symbol)> = buttons(&media, at).into_iter().map(|button| (button.key, button.symbol)).collect();
        let expected = [("back", Symbol::Previous), ("toggle", Symbol::Pause), ("forward", Symbol::Next)]
            .map(|(key, symbol)| (key.to_string(), symbol));
        assert_eq!(keys, expected);
        media.set("buttons", &json!(false)).unwrap();
        assert!(buttons(&media, at).is_empty());
        assert_eq!(media.idle(at).parts[1..], [Part::Title("Teardrop".into()), Part::Detail("Massive Attack".into())]);
    }

    #[test]
    fn a_dock_that_saved_the_old_off_default_gets_the_buttons() {
        let mut sources: Vec<Box<dyn Integration>> = vec![Box::new(Media::new(None))];
        settings::apply(sources.iter_mut(), &json!({ "media": { "controls": false } }));
        assert_eq!(sources[0].settings(), json!({ "buttons": true }));
    }

    #[test]
    fn a_marble_button_the_app_does_not_offer_is_shown_dead() {
        let mut media = Media::new(None);
        let at = Instant::now();
        let mut single = song();
        single["forward"] = json!(false);
        post(&mut media, "now", single, at);
        let live: Vec<bool> = buttons(&media, at).iter().map(|button| button.live).collect();
        assert_eq!(live, [true, true, false]);
        let mut bare = song();
        for key in ["back", "toggle", "forward"] {
            bare[key] = json!(false);
        }
        post(&mut media, "now", bare, at);
        assert!(buttons(&media, at).is_empty(), "an app with no controls gets no buttons");
    }

    #[test]
    fn a_video_in_a_browser_keeps_its_buttons_in_the_card_only() {
        let mut media = Media::new(None);
        let at = Instant::now();
        for app in ["chrome.exe", "MSEdge", "308046B0AF4A39CB"] {
            let mut video = song();
            video["app"] = json!(app);
            post(&mut media, "now", video, at);
            assert!(buttons(&media, at).is_empty(), "{app} gets no marble buttons");
            let card = player(&media, at);
            assert!(card.back && card.toggle && card.forward, "{app} keeps them in the card");
        }
    }

    #[test]
    fn music_keeps_its_marble_buttons_in_a_browser_or_without_an_album() {
        let mut media = Media::new(None);
        let at = Instant::now();
        let mut web = song();
        web["app"] = json!("Chrome");
        web["album"] = json!("Mezzanine");
        post(&mut media, "now", web, at);
        assert_eq!(buttons(&media, at).len(), 3, "music on the web names its album");
        post(&mut media, "now", song(), at);
        assert_eq!(buttons(&media, at).len(), 3, "a player gets them with no album");
    }

    #[test]
    fn pausing_from_the_marble_turns_its_button_to_play_and_keeps_it_after_the_wait() {
        let (remote, _listener) = media::channel();
        let mut media = Media::new(Some(remote));
        let at = Instant::now();
        post(&mut media, "now", song(), at);
        media.press("toggle", None, at);
        assert_eq!(buttons(&media, at)[1].symbol, Symbol::Play);
        assert_eq!(media.idle(at).parts[3], Part::Detail("Paused".into()));
        let rested = at + LINGER;
        let parts = media.idle(rested).parts;
        assert_eq!(parts.len(), 2, "the song's name leaves, the buttons stay to resume it: {parts:?}");
        assert_eq!(buttons(&media, rested)[1].symbol, Symbol::Play);
    }

    #[test]
    fn a_call_or_silence_has_no_marble_buttons() {
        let mut media = Media::new(None);
        let at = Instant::now();
        post(&mut media, "now", json!({ "volume": 0.3 }), at);
        assert_eq!(media.idle(at).parts, [Part::Glyph(Glyph::Music, INK)]);
        let mut calling = song();
        calling["call"] = json!("Zoom.exe");
        post(&mut media, "now", calling, at);
        assert!(buttons(&media, at).is_empty());
    }

    #[test]
    fn the_buttons_setting_takes_only_on_or_off() {
        let mut media = Media::new(None);
        assert!(media.set("buttons", &json!("yes")).is_err());
        assert!(media.set("loud", &json!(true)).is_err());
        assert_eq!(media.fields()[0].key, "buttons");
    }

    #[test]
    fn app_names_read_like_people_say_them() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("Chrome"), "Chrome");
        assert_eq!(app_name("MSEdge"), "Edge");
        assert_eq!(app_name("308046B0AF4A39CB"), "Firefox");
        assert_eq!(app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(app_name("C:\\Tools\\Winamp.exe"), "Winamp");
        assert_eq!(app_name("Contoso.Radio_abc123!App"), "Radio");
    }
}
