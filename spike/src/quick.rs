use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use serde_json::{json, Value};
use windows::core::{implement, w, Result, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, MMDeviceEnumerator, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};
use windows::Win32::System::Power::{PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest};
use windows::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

use crate::inbox::Post;
use policy::IPolicyConfig;

const SETTLE: Duration = Duration::from_millis(40);
const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];
const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 2 };
const FULL_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
const VIA: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822), pid: 2 };
const POWER_REQUEST_CONTEXT_VERSION: u32 = 0;
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const REASON: PCWSTR = w!("Marbles keeps this PC awake (Quick settings)");

// Windows has no public call to change the default audio device. IPolicyConfig is the private one its own Sound
// settings use, as do EarTrumpet and SoundSwitch. Only set_default_endpoint is called: the slots before it keep the
// vtable in order.
#[allow(dead_code)]
mod policy {
    use windows::core::{interface, IUnknown, IUnknown_Vtbl, HRESULT, PCWSTR};
    use windows::Win32::Media::Audio::ERole;

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn get_mix_format(&self) -> HRESULT;
        fn get_device_format(&self) -> HRESULT;
        fn reset_device_format(&self) -> HRESULT;
        fn set_device_format(&self) -> HRESULT;
        fn get_processing_period(&self) -> HRESULT;
        fn set_processing_period(&self) -> HRESULT;
        fn get_share_mode(&self) -> HRESULT;
        fn set_share_mode(&self) -> HRESULT;
        fn get_property_value(&self) -> HRESULT;
        fn set_property_value(&self) -> HRESULT;
        pub fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    }
}

pub enum Order {
    Default(String),
    Awake(bool),
}

enum Note {
    Order(Order),
    Changed,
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
            note!("quick settings stopped: {e:?}");
        }
    });
}

fn run(listener: Listener, post: &Post) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let _watching = Watching::start(&enumerator, &listener.sender);
    let mut awake: Option<Awake> = None;
    let mut posted: Option<Value> = None;
    loop {
        let now = list(&enumerator);
        if posted.as_ref() != Some(&now) {
            post.send("quick", "devices", now.to_string().into_bytes());
            posted = Some(now);
        }
        let Ok(first) = listener.receiver.recv() else {
            return Ok(());
        };
        let mut next = Some(first);
        while let Some(note) = next.take() {
            if let Note::Order(order) = note {
                obey(order, &mut awake);
            }
            next = match listener.receiver.recv_timeout(SETTLE) {
                Ok(note) => Some(note),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
        }
    }
}

fn obey(order: Order, awake: &mut Option<Awake>) {
    match order {
        Order::Default(id) => {
            if let Err(e) = make_default(&id) {
                note!("quick settings: {id} not made the default: {e:?}");
            }
        }
        Order::Awake(false) => *awake = None,
        Order::Awake(true) => {
            if awake.is_some() {
                return;
            }
            match Awake::hold() {
                Ok(held) => *awake = Some(held),
                Err(e) => note!("quick settings: the PC can't be kept awake: {e:?}"),
            }
        }
    }
}

fn make_default(id: &str) -> Result<()> {
    let config: IPolicyConfig = unsafe { CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)? };
    let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    for role in ROLES {
        unsafe { config.set_default_endpoint(PCWSTR(wide.as_ptr()), role).ok()? };
    }
    Ok(())
}

fn list(enumerator: &IMMDeviceEnumerator) -> Value {
    json!({
        "outputs": devices(enumerator, eRender),
        "inputs": devices(enumerator, eCapture),
        "output": default(enumerator, eRender),
        "input": default(enumerator, eCapture),
    })
}

fn devices(enumerator: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<Value> {
    let Ok(all) = (unsafe { enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }) else {
        return Vec::new();
    };
    let count = unsafe { all.GetCount() }.unwrap_or(0);
    (0..count).filter_map(|index| describe(&unsafe { all.Item(index) }.ok()?)).collect()
}

fn describe(device: &IMMDevice) -> Option<Value> {
    let id = id(device)?;
    let store = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    let name = text(&store, &NAME).or_else(|| text(&store, &FULL_NAME))?;
    let via = text(&store, &VIA).unwrap_or_default();
    Some(json!({ "id": id, "name": name, "via": via }))
}

fn default(enumerator: &IMMDeviceEnumerator, flow: EDataFlow) -> Option<String> {
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(flow, eConsole) }.ok()?;
    id(&device)
}

fn id(device: &IMMDevice) -> Option<String> {
    let raw = unsafe { device.GetId() }.ok()?;
    let id = unsafe { raw.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(raw.0 as *const c_void)) };
    id
}

fn text(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    let mut value = unsafe { store.GetValue(key) }.ok()?;
    let text = unsafe {
        let inner = &value.Anonymous.Anonymous;
        match inner.vt {
            VT_LPWSTR => inner.Anonymous.pwszVal.to_string().ok(),
            _ => None,
        }
    };
    let _ = unsafe { PropVariantClear(&mut value) };
    text.map(|text| text.trim().to_string()).filter(|text| !text.is_empty())
}

struct Awake(HANDLE);

impl Awake {
    fn hold() -> Result<Awake> {
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(REASON.as_ptr() as *mut u16) },
        };
        let held = Awake(unsafe { PowerCreateRequest(&context)? });
        unsafe { PowerSetRequest(held.0, PowerRequestSystemRequired)? };
        Ok(held)
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        unsafe {
            let _ = PowerClearRequest(self.0, PowerRequestSystemRequired);
            let _ = CloseHandle(self.0);
        }
    }
}

struct Watching {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Watching {
    fn start(enumerator: &IMMDeviceEnumerator, sender: &Sender<Note>) -> Option<Watching> {
        let client: IMMNotificationClient = Changes(sender.clone()).into();
        if let Err(e) = unsafe { enumerator.RegisterEndpointNotificationCallback(&client) } {
            note!("quick settings: audio device changes not followed: {e:?}");
            return None;
        }
        Some(Watching { enumerator: enumerator.clone(), client })
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        unsafe {
            let _ = self.enumerator.UnregisterEndpointNotificationCallback(&self.client);
        }
    }
}

#[implement(IMMNotificationClient)]
struct Changes(Sender<Note>);

impl Changes {
    fn tell(&self) {
        let _ = self.0.send(Note::Changed);
    }
}

impl IMMNotificationClient_Impl for Changes_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.tell();
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.tell();
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.tell();
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, _: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if role == eConsole {
            self.tell();
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        if *key == NAME || *key == VIA {
            self.tell();
        }
        Ok(())
    }
}
