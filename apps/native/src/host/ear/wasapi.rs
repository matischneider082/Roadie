//! Microphones on Windows, through WASAPI.
//!
//! Inputs are opened in shared mode, so other programs can keep using them. Windows is asked for the
//! raw signal: its noise suppression and automatic volume, meant for speech, spoil a ringing string.

use super::{Control, Input, Inputs, Listener, Mix, Trouble, Wish, STALLED};
use std::{
    ffi::c_void,
    sync::{atomic::Ordering, Arc},
    thread::{self, Thread},
};
use windows::{
    core::{implement, w, Error, Result, HRESULT, PCWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE, PROPERTYKEY, WAIT_OBJECT_0},
        Media::Audio::*,
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
                STGM_READ,
            },
            Threading::{
                AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
                WaitForSingleObject,
            },
        },
    },
};

/// Asked of Windows when it has to convert, because the input's own format is unusual.
const PLAIN_RATE: u32 = 48_000;

impl From<&Error> for Trouble {
    fn from(e: &Error) -> Self {
        const NOT_FOUND: HRESULT = HRESULT(0x8007_0490_u32 as i32);
        const NO_FILE: HRESULT = HRESULT(0x8007_0002_u32 as i32);
        match e.code() {
            NOT_FOUND => Self::Nothing,
            NO_FILE | AUDCLNT_E_DEVICE_INVALIDATED | AUDCLNT_E_RESOURCES_INVALIDATED => Self::Gone,
            E_ACCESSDENIED => Self::Blocked,
            AUDCLNT_E_DEVICE_IN_USE | AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => Self::Busy,
            AUDCLNT_E_SERVICE_NOT_RUNNING => Self::NoService,
            code => Self::Other(code.0),
        }
    }
}

/// Where the sound comes from. Tests listen to what the computer itself plays, which exercises the
/// same path without switching on a microphone.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Input,
    #[cfg_attr(not(test), allow(dead_code))]
    Loopback,
}

impl Origin {
    fn flow(self) -> EDataFlow {
        match self {
            Self::Input => eCapture,
            Self::Loopback => eRender,
        }
    }
}

// ---------------------------------------------------------------- the thread

/// Opens nothing.
pub(super) fn inputs() -> Vec<Input> {
    // SAFETY: plain COM start-up for this thread, and standard activation. Everything made here is released
    // before the function returns.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL);
        devices.map_or_else(|_| vec![], |devices| list(&devices, eCapture))
    }
}

/// The listening thread.
pub(super) fn run(listener: &mut Listener) {
    run_from(listener, Origin::Input);
}

fn run_from(listener: &mut Listener, origin: Origin) {
    let _priority = Priority::enter();
    // SAFETY: plain COM start-up for this thread. It is not undone, because everything made
    // here is released by the time the thread ends.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // SAFETY: standard COM activation.
    let devices: Result<IMMDeviceEnumerator> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
    let devices = match devices {
        Ok(devices) => devices,
        Err(e) => return listener.report(super::Report::Failed(Trouble::from(&e))),
    };
    let watcher: IMMNotificationClient = Watcher {
        control: listener.control.clone(),
        thread: thread::current(),
    }
    .into();
    // SAFETY: `watcher` outlives the registration, which ends below.
    let _ = unsafe { devices.RegisterEndpointNotificationCallback(&watcher) };
    let all = Devices { devices, origin };
    listener.keep_listening(&all);
    // SAFETY: registered above.
    let _ = unsafe { all.devices.UnregisterEndpointNotificationCallback(&watcher) };
}

struct Devices {
    devices: IMMDeviceEnumerator,
    origin: Origin,
}

impl Inputs for Devices {
    type Stream = Stream;

    fn list(&self) -> Vec<Input> {
        list(&self.devices, self.origin.flow())
    }

    fn open(&self, wish: &Wish) -> std::result::Result<(Stream, Input), Trouble> {
        let device = find(&self.devices, self.origin.flow(), wish.input.as_deref())
            .map_err(|e| Trouble::from(&e))?;
        let stream = Stream::open(&device, self.origin, wish).map_err(|e| Trouble::from(&e))?;
        let input = Input {
            id: device_id(&device).unwrap_or_default(),
            name: device_name(&device),
            is_default: false,
        };
        Ok((stream, input))
    }
}

/// Asks Windows to schedule this thread like other programs that record.
struct Priority(Option<HANDLE>);

impl Priority {
    fn enter() -> Self {
        let mut task = 0;
        // SAFETY: `task` outlives the call.
        Self(unsafe { AvSetMmThreadCharacteristicsW(w!("Capture"), &mut task) }.ok())
    }
}

impl Drop for Priority {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            // SAFETY: created by `enter` on this same thread.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

/// Windows tells us here when devices come and go.
#[implement(IMMNotificationClient)]
struct Watcher {
    control: Arc<Control>,
    thread: Thread,
}

impl Watcher {
    fn look_again(&self) {
        self.control.look_again.store(true, Ordering::Release);
        self.thread.unpark();
    }
}

impl IMMNotificationClient_Impl for Watcher_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eCapture && role == eMultimedia {
            self.look_again();
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.look_again();
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.look_again();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.look_again();
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------- devices

/// The chosen device, or the one Windows prefers.
fn find(devices: &IMMDeviceEnumerator, flow: EDataFlow, wanted: Option<&str>) -> Result<IMMDevice> {
    let Some(id) = wanted else {
        // SAFETY: a plain COM call.
        return unsafe { devices.GetDefaultAudioEndpoint(flow, eMultimedia) };
    };
    let gone = || Error::from(AUDCLNT_E_DEVICE_INVALIDATED);
    let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
    // SAFETY: `id` ends with a zero and outlives the calls.
    unsafe {
        let device = devices.GetDevice(PCWSTR(id.as_ptr())).map_err(|_| gone())?;
        if device.GetState()? != DEVICE_STATE_ACTIVE {
            return Err(gone());
        }
        Ok(device)
    }
}

/// Everything that is plugged in and switched on, the preferred one first.
fn list(devices: &IMMDeviceEnumerator, flow: EDataFlow) -> Vec<Input> {
    let preferred = find(devices, flow, None).ok().and_then(|d| device_id(&d));
    let mut inputs = vec![];
    // SAFETY: plain COM calls on live objects.
    unsafe {
        let Ok(all) = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
            return inputs;
        };
        for index in 0..all.GetCount().unwrap_or(0) {
            let Ok(device) = all.Item(index) else {
                continue;
            };
            if let Some(id) = device_id(&device) {
                inputs.push(Input {
                    name: device_name(&device),
                    is_default: preferred.as_ref() == Some(&id),
                    id,
                });
            }
        }
    }
    inputs.sort_by(|a, b| (b.is_default, &a.name).cmp(&(a.is_default, &b.name)));
    inputs
}

/// Windows' own name for a device, which never changes.
fn device_id(device: &IMMDevice) -> Option<String> {
    // SAFETY: Windows hands over a string that is ours to free.
    unsafe {
        let id = device.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as *const c_void));
        text
    }
}

fn device_name(device: &IMMDevice) -> String {
    // SAFETY: COM calls on live objects.
    let name = unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .map(|value| value.to_string())
    };
    name.ok()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Microphone".into())
}

// ---------------------------------------------------------------- one WASAPI stream

/// Windows signals this event whenever there is new sound.
struct Signal(HANDLE);

impl Signal {
    fn new() -> Result<Self> {
        // SAFETY: no pointers are passed.
        unsafe { CreateEventW(None, false, false, None) }.map(Self)
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        // SAFETY: nothing else closes the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// An open input. Samples are 32-bit floats.
struct Stream {
    client: IAudioClient3,
    capture: IAudioCaptureClient,
    signal: Signal,
    origin: Origin,
    rate: u32,
    channels: usize,
    mix: Mix,
    /// One channel, ready for the finder.
    mono: Vec<f32>,
}

/// A format allocated by Windows.
struct MixFormat(*mut WAVEFORMATEX);

impl Drop for MixFormat {
    fn drop(&mut self) {
        // SAFETY: `GetMixFormat` hands over ownership.
        unsafe { CoTaskMemFree(Some(self.0 as *const c_void)) };
    }
}

impl MixFormat {
    /// Rate and channels, if the samples are the 32-bit floats they nearly always are.
    fn as_float(&self) -> Option<(u32, u16)> {
        const FLOAT: u16 = 3;
        const EXTENSIBLE: u16 = 0xFFFE;
        // SAFETY: Windows returned a valid format, and an extensible one is followed by its
        // extension. The struct is packed, so it is copied.
        unsafe {
            let f = *self.0;
            let tag = match f.wFormatTag {
                EXTENSIBLE if f.cbSize >= 22 => {
                    (*(self.0 as *const WAVEFORMATEXTENSIBLE)).SubFormat.data1 as u16
                }
                tag => tag,
            };
            let fits = tag == FLOAT && f.wBitsPerSample == 32 && f.nChannels > 0;
            fits.then_some((f.nSamplesPerSec, f.nChannels))
        }
    }
}

impl Stream {
    fn open(device: &IMMDevice, origin: Origin, wish: &Wish) -> Result<Self> {
        // Not every driver offers the raw signal, nor portions shorter than usual. A client that refused cannot be
        // used again.
        let open = |raw, quick| Self::open_as(device, origin, wish, raw, quick);
        if wish.quick {
            for raw in [true, false] {
                if let Ok(stream) = open(raw, true) {
                    return Ok(stream);
                }
            }
        }
        open(true, false).or_else(|_| open(false, false))
    }

    fn open_as(
        device: &IMMDevice,
        origin: Origin,
        wish: &Wish,
        raw: bool,
        quick: bool,
    ) -> Result<Self> {
        let signal = Signal::new()?;
        // SAFETY: plain COM calls on live objects; all pointers outlive the calls they are used in.
        unsafe {
            let client: IAudioClient3 = device.Activate(CLSCTX_ALL, None)?;
            if raw {
                client.SetClientProperties(&AudioClientProperties {
                    cbSize: size_of::<AudioClientProperties>() as u32,
                    eCategory: AudioCategory_Other,
                    Options: AUDCLNT_STREAMOPTIONS_RAW,
                    ..Default::default()
                })?;
            }
            let mut flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
            if origin == Origin::Loopback {
                flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
            }
            let mix = MixFormat(client.GetMixFormat()?);
            let (rate, channels) = match mix.as_float() {
                Some(format) if quick => {
                    let [mut usual, mut step, mut shortest, mut longest] = [0; 4];
                    client.GetSharedModeEnginePeriod(
                        mix.0,
                        &mut usual,
                        &mut step,
                        &mut shortest,
                        &mut longest,
                    )?;
                    client.InitializeSharedAudioStream(flags, shortest, mix.0, None)?;
                    format
                }
                None if quick => return Err(Error::from(AUDCLNT_E_UNSUPPORTED_FORMAT)),
                Some(format) => {
                    client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, mix.0, None)?;
                    format
                }
                None => {
                    flags |= AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
                    let plain = plain_format();
                    client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, &plain, None)?;
                    (plain.nSamplesPerSec, plain.nChannels)
                }
            };
            client.SetEventHandle(signal.0)?;
            let room = client.GetBufferSize()? as usize;
            Ok(Self {
                capture: client.GetService()?,
                client,
                signal,
                origin,
                rate,
                channels: usize::from(channels),
                mix: Mix::new(wish),
                mono: vec![0.0; room],
            })
        }
    }

    /// Pass on everything that has arrived, one channel of it.
    fn read(&mut self, each: &mut dyn FnMut(&[f32])) -> Result<()> {
        loop {
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            // SAFETY: the pointers are to live values. An empty buffer is not lent.
            unsafe {
                if self.capture.GetNextPacketSize()? == 0 {
                    return Ok(());
                }
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            }
            let count = (frames as usize).min(self.mono.len());
            let mono = &mut self.mono[..count];
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                mono.fill(0.0);
            } else {
                // SAFETY: Windows lends `frames` frames of 32-bit floats, aligned to a frame, until
                // `ReleaseBuffer`.
                let lent = unsafe {
                    std::slice::from_raw_parts(data as *const f32, count * self.channels)
                };
                self.mix.pick(lent, self.channels, mono);
            }
            each(mono);
            // SAFETY: returns exactly what `GetBuffer` lent.
            unsafe { self.capture.ReleaseBuffer(frames) }?;
        }
    }
}

impl super::Stream for Stream {
    fn rate(&self) -> f32 {
        self.rate as f32
    }

    fn start(&mut self) -> std::result::Result<(), Trouble> {
        // SAFETY: the client is initialised.
        unsafe { self.client.Start() }.map_err(|e| Trouble::from(&e))
    }

    fn next(&mut self, each: &mut dyn FnMut(&[f32])) -> std::result::Result<(), Trouble> {
        // SAFETY: the handle lives as long as `self`.
        let woke = unsafe { WaitForSingleObject(self.signal.0, STALLED.as_millis() as u32) };
        // What the computer plays arrives only while it plays something.
        if woke != WAIT_OBJECT_0 && self.origin == Origin::Input {
            return Err(Trouble::Gone);
        }
        self.read(each).map_err(|e| Trouble::from(&e))
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: stopping a stream that already failed is harmless.
        let _ = unsafe { self.client.Stop() };
    }
}

/// 32-bit float stereo, for when Windows has to convert.
fn plain_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: 3,
        nChannels: 2,
        nSamplesPerSec: PLAIN_RATE,
        nAvgBytesPerSec: PLAIN_RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{tests::try_out, Ear, Report};
    use super::*;
    use crate::host::wake::WakeThread;

    #[test]
    fn troubles_are_told_apart() {
        for (code, trouble) in [
            (HRESULT(0x8007_0490_u32 as i32), Trouble::Nothing),
            (E_ACCESSDENIED, Trouble::Blocked),
            (AUDCLNT_E_DEVICE_IN_USE, Trouble::Busy),
            (AUDCLNT_E_DEVICE_INVALIDATED, Trouble::Gone),
            (HRESULT(-5), Trouble::Other(-5)),
        ] {
            assert_eq!(Trouble::from(&Error::from(code)), trouble);
        }
    }

    /// The whole path with what the speakers are playing, if anything, instead of a microphone:
    /// `cargo test -p roadie ear -- --ignored loopback --nocapture`
    #[test]
    #[ignore = "needs a sound device"]
    fn loopback_opens_and_closes() {
        let waking = WakeThread::start(|| {});
        let run_it = |listener: &mut Listener| run_from(listener, Origin::Loopback);
        let ear = Ear::open_with(None, waking.waker(), run_it);
        let (reports, heard) = try_out(ear, 1.5);
        println!("{} readings", heard.len());
        let opened = |r: &Report| matches!(r, Report::Listening(_));
        assert!(reports.iter().any(opened), "{reports:?}");
    }
}
