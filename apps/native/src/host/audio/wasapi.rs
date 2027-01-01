//! Sound on Windows: feeds the engine to the default playback device through WASAPI.
//!
//! Streams are opened in shared mode, so other programs keep sounding. The shared low-latency
//! interface (`IAudioClient3`) with the driver's shortest period is tried first, then the ordinary
//! one.
//!
//! *Fast response* opens the device in exclusive mode instead and writes a little every millisecond.
//! It silences other programs, so it is only used while somebody is there to play.
//!
//! The usual recipe, an exclusive stream that signals when it wants 3 ms more, does not work on the
//! Realtek driver this was written on. While a stream starts, that driver swallows whatever it is
//! offered as fast as it can, and then stays that far behind for good: about 100 ms, when sharing
//! the device costs 28. So here the stream is rationed. The device's own clock tells what has been
//! heard, and no more than [`Pace`] is ever written ahead of that. Since drivers differ, a fast
//! stream is timed after a moment, and given up again if it is not faster than sharing.

use super::{
    keep_playing, lock, sample::Sample, Gauges, Refusal, Report, Stage, Stopped, StreamInfo,
    FADE_IN_SECS, FALLBACK_RATE, NATIVE_RATES,
};
use crate::host::{
    bridge::{AudioEnd, Rig},
    format::Ramp,
    timing::{Cushion, Deadline, Dropouts, LoadMeter, Pace},
};
use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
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
                AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
                AvSetMmThreadPriority, CreateEventW, CreateWaitableTimerExW, SetEvent,
                SetWaitableTimer, WaitForMultipleObjects, WaitForSingleObject, AVRT_PRIORITY_HIGH,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            },
        },
    },
};

/// Fast response has the device to itself.
pub const FAST_SILENCES_OTHERS: bool = true;
/// The delay is the way of the last frame written.
pub const DELAY_COUNTS_THE_PORTION: bool = true;

// ---------------------------------------------------------------- signals

/// Something Windows signals and a thread can wait for: an auto-reset event or a timer.
struct Event(HANDLE);

// SAFETY: event handles may be used from any thread; the wrapper closes it exactly once.
unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    fn new() -> Result<Self> {
        // SAFETY: no pointers are passed.
        unsafe { CreateEventW(None, false, false, None) }.map(Self)
    }
    /// Signals by itself, every millisecond.
    fn ticking() -> Result<Self> {
        const ALL_ACCESS: u32 = 0x1F_0003;
        const HUNDRED_NS: i64 = -10_000;
        // SAFETY: the due time outlives the call; without a routine there is nothing to call back.
        unsafe {
            let timer = CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                ALL_ACCESS,
            )
            .map(Self)?;
            SetWaitableTimer(timer.0, &HUNDRED_NS, 1, None, None, false)?;
            Ok(timer)
        }
    }
    fn set(&self) {
        // SAFETY: the handle lives as long as `self`.
        let _ = unsafe { SetEvent(self.0) };
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: nothing else closes the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Requests from other threads. The event interrupts whatever the audio thread is waiting for.
pub struct Control {
    event: Event,
    stop: AtomicBool,
    reopen: AtomicBool,
    fast: AtomicBool,
}

impl Control {
    /// The error is a sentence for the user.
    pub fn new(fast: bool) -> std::result::Result<Self, String> {
        let event = Event::new().map_err(|why| {
            eprintln!("no event for the audio thread: {why}");
            NOT_STARTED
        })?;
        Ok(Self {
            event,
            stop: AtomicBool::new(false),
            reopen: AtomicBool::new(false),
            fast: AtomicBool::new(fast),
        })
    }
    pub fn set_fast(&self, fast: bool) {
        if self.fast.swap(fast, Ordering::AcqRel) != fast {
            self.event.set();
        }
    }
    fn fast(&self) -> bool {
        self.fast.load(Ordering::Acquire)
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.event.set();
    }
    pub fn reopen(&self) {
        self.reopen.store(true, Ordering::Release);
        self.event.set();
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    /// True once per request.
    pub fn take_reopen(&self) -> bool {
        self.reopen.swap(false, Ordering::AcqRel)
    }
    /// Wait this long, or until there is a request.
    pub fn nap(&self, time: Duration) {
        // SAFETY: the handle lives as long as `self`.
        unsafe { WaitForSingleObject(self.event.0, time.as_millis() as u32) };
    }
}

/// Windows tells us here when the default device changes.
#[implement(IMMNotificationClient)]
struct DeviceWatcher(Arc<Control>);

impl IMMNotificationClient_Impl for DeviceWatcher_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            self.0.reopen();
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------- the thread

/// The audio thread.
pub fn run(stage: Stage, control: Arc<Control>) {
    let _priority = ProAudio::enter();
    // SAFETY: plain COM start-up for this thread. It is never uninitialised, as the thread ends
    // with the program.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // SAFETY: standard COM activation.
    let devices: Result<IMMDeviceEnumerator> =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
    let watcher: IMMNotificationClient = DeviceWatcher(control.clone()).into();
    if let Ok(devices) = &devices {
        // SAFETY: `watcher` outlives the registration, which ends below.
        let _ = unsafe { devices.RegisterEndpointNotificationCallback(&watcher) };
    }
    let mut player = Player {
        control: control.clone(),
        memory: Memory::default(),
    };
    let stage = Mutex::new(stage);
    keep_playing(&stage, &control, || {
        let ended = match &devices {
            Ok(devices) => player.play_default_device(&mut lock(&stage), devices),
            Err(e) => Err(e.clone()),
        };
        ended
            .map(|_| ())
            .map_err(|e| Stopped::NoSound(plain_words(&e)))
    });
    if let Ok(devices) = &devices {
        // SAFETY: registered above.
        let _ = unsafe { devices.UnregisterEndpointNotificationCallback(&watcher) };
    }
}

/// What we have learned about one playback device during this session.
#[derive(Clone, Copy, Debug, Default)]
struct DeviceMemory {
    /// What fast response has got away with so far on this device.
    pace: Pace,
    /// The delay last measured while sharing this device, in milliseconds.
    shared_ms: Option<f32>,
    /// Turned out to be unable to do fast response, so it is not asked again.
    cannot_be_fast: bool,
}

/// Per-device timing memory so switching devices never poisons another device's fast-response bar
/// or pace.
#[derive(Default)]
struct Memory(Vec<(String, DeviceMemory)>);

impl Memory {
    fn get(&self, id: Option<&str>) -> DeviceMemory {
        let Some(id) = id else {
            return DeviceMemory::default();
        };
        self.0
            .iter()
            .find(|(known, _)| known == id)
            .map(|(_, state)| *state)
            .unwrap_or_default()
    }

    fn entry(&mut self, id: &str) -> &mut DeviceMemory {
        let at = match self.0.iter().position(|(known, _)| known == id) {
            Some(at) => at,
            None => {
                self.0.push((id.to_owned(), DeviceMemory::default()));
                self.0.len() - 1
            }
        };
        &mut self.0[at].1
    }

    fn record_pace(&mut self, id: Option<&str>, pace: Pace) {
        if let Some(id) = id {
            self.entry(id).pace = pace;
        }
    }

    fn record_shared(&mut self, id: Option<&str>, ms: f32) {
        if let Some(id) = id {
            self.entry(id).shared_ms = Some(ms);
        }
    }

    fn forbid_fast(&mut self, id: Option<&str>) {
        if let Some(id) = id {
            self.entry(id).cannot_be_fast = true;
        }
    }
}

struct Player {
    control: Arc<Control>,
    memory: Memory,
}

/// Why a stream ended without an error.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ended {
    Stop,
    Reopen,
    /// Fast response is no faster than sharing the device.
    NotFaster,
}

impl Player {
    fn play_default_device(
        &mut self,
        stage: &mut Stage,
        devices: &IMMDeviceEnumerator,
    ) -> Result<Ended> {
        self.control.take_reopen();
        // SAFETY: a plain COM call.
        let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }?;
        let id = device_id(&device);
        let mut stream = self.open(stage, &device, id.as_deref())?;
        stage.rig_for(stream.info.sample_rate);
        stage
            .gauges
            .latency_ms
            .store(stream.millis().to_bits(), Ordering::Relaxed);
        stage.report(Report::Opened(stream.info.clone()));
        let rig = stage.rig.as_mut().expect("rig_for made one");
        let ended = stream.play(rig, &mut stage.end, &self.control, &stage.gauges);
        match &stream.queue {
            Queue::Exclusive(trial) => self.memory.record_pace(id.as_deref(), trial.pace),
            // A stream that did not last long enough to be measured says nothing.
            Queue::Shared(_) => {
                if let Some(ms) = stream.measured_ms() {
                    self.memory.record_shared(id.as_deref(), ms);
                }
            }
        }
        if matches!(ended, Ok(Ended::NotFaster)) {
            self.memory.forbid_fast(id.as_deref());
            stage.report(Report::FastRefused(Refusal::NotFaster));
        }
        ended
    }

    /// Open the device the way it was asked for, or else the way that always works.
    fn open(&mut self, stage: &mut Stage, device: &IMMDevice, id: Option<&str>) -> Result<Stream> {
        let wanted = self.control.fast();
        let remembered = self.memory.get(id);
        if remembered.cannot_be_fast {
            let mut stream = Stream::shared(device, wanted)?;
            stream.info.can_be_exclusive = false;
            return Ok(stream);
        }
        if !wanted {
            return Stream::shared(device, false);
        }
        let trial = Trial::new(remembered.pace, remembered.shared_ms);
        let refused = match Stream::exclusive(device, stage.rate(), trial) {
            Ok(stream) => return Ok(stream),
            Err(e) => Refusal::from(&e),
        };
        // When sharing fails as well, the trouble is with the device and not with fast response.
        let stream = Stream::shared(device, true)?;
        stage.report(Report::FastRefused(refused));
        Ok(stream)
    }
}

/// Asks Windows to schedule this thread like other professional audio programs.
struct ProAudio(Option<HANDLE>);

impl ProAudio {
    fn enter() -> Self {
        let mut task = 0;
        // SAFETY: `task` outlives the call.
        let handle = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task) }.ok();
        if let Some(handle) = handle {
            // SAFETY: the handle was just created.
            let _ = unsafe { AvSetMmThreadPriority(handle, AVRT_PRIORITY_HIGH) };
        }
        Self(handle)
    }
}

impl Drop for ProAudio {
    fn drop(&mut self) {
        if let Some(handle) = self.0 {
            // SAFETY: created by `enter` on this same thread.
            let _ = unsafe { AvRevertMmThreadCharacteristics(handle) };
        }
    }
}

// ---------------------------------------------------------------- one WASAPI stream

/// An open playback stream on one device.
struct Stream {
    client: IAudioClient3,
    render: IAudioRenderClient,
    clock: Option<Clock>,
    signal: Event,
    info: StreamInfo,
    sample: Sample,
    /// Frames the device buffer holds.
    buffer: u32,
    queue: Queue,
    /// Fast response was wanted when this stream was opened, whether or not it was granted.
    wanted_fast: bool,
    ramp: Ramp,
    left: Vec<f32>,
    right: Vec<f32>,
}

/// How much to write each time Windows asks.
enum Queue {
    /// Shared: top up to the cushion.
    Shared(Cushion),
    /// Exclusive: a little at a time, never further ahead of the speakers than the pace says.
    Exclusive(Trial),
}

/// What a fast stream has to prove.
#[derive(Clone, Copy)]
struct Trial {
    pace: Pace,
    /// Longest delay, in milliseconds, that is still worth silencing other programs for.
    bar_ms: f32,
    passed: bool,
    dropouts: Dropouts,
}

impl Trial {
    /// By then the delay has been measured a few times.
    const AT_SECS: f64 = 1.5;
    /// A shorter gain than this cannot be felt.
    const WORTH_MS: f32 = 4.0;
    /// What sharing costs on most computers.
    const TYPICAL_SHARED_MS: f32 = 28.0;

    fn new(pace: Pace, shared_ms: Option<f32>) -> Self {
        Self {
            pace,
            bar_ms: shared_ms.unwrap_or(Self::TYPICAL_SHARED_MS) - Self::WORTH_MS,
            passed: false,
            dropouts: Dropouts::default(),
        }
    }

    /// Judges once, as soon as it can. False when the stream should be given up.
    fn worth_it(&mut self, now: f64, measured_ms: f32) -> bool {
        if self.passed || now < Self::AT_SECS {
            return true;
        }
        self.passed = measured_ms <= self.bar_ms;
        self.passed
    }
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
    fn rate_and_channels(&self) -> (u32, u16) {
        // SAFETY: Windows returned a valid format; the struct is packed, so copy the fields.
        unsafe { ((*self.0).nSamplesPerSec, (*self.0).nChannels) }
    }

    /// Whether the engine's floats can be written as they are.
    fn is_native(&self) -> bool {
        const FLOAT: u16 = 3;
        const EXTENSIBLE: u16 = 0xFFFE;
        // SAFETY: as above; an extensible format is followed by its extension.
        unsafe {
            let f = *self.0;
            let tag = match f.wFormatTag {
                EXTENSIBLE if f.cbSize >= 22 => {
                    (*(self.0 as *const WAVEFORMATEXTENSIBLE)).SubFormat.data1 as u16
                }
                tag => tag,
            };
            tag == FLOAT
                && f.wBitsPerSample == 32
                && f.nChannels > 0
                && NATIVE_RATES.contains(&{ f.nSamplesPerSec })
        }
    }
}

/// 32-bit float stereo, for when Windows has to convert.
fn plain_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: 3,
        nChannels: 2,
        nSamplesPerSec: FALLBACK_RATE,
        nAvgBytesPerSec: FALLBACK_RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

impl Stream {
    /// Play alongside other programs. This works on every device.
    fn shared(device: &IMMDevice, wanted_fast: bool) -> Result<Self> {
        let client = new_client(device)?;
        // SAFETY: plain COM calls on live objects throughout.
        let mix = MixFormat(unsafe { client.GetMixFormat() }?);
        let mut stream = if mix.is_native() {
            Self::shared_as_is(device, client, &mix)
        } else {
            Self::shared_converted(device, client)
        }?;
        stream.info.can_be_exclusive = can_be_exclusive(device, mix.rate_and_channels());
        stream.wanted_fast = wanted_fast;
        Ok(stream)
    }

    fn shared_as_is(device: &IMMDevice, client: IAudioClient3, mix: &MixFormat) -> Result<Self> {
        let (rate, channels) = mix.rate_and_channels();
        let (client, period) = match open_low_latency(device, client, mix) {
            Ok(opened) => opened,
            Err(_) => {
                // A client that refused once cannot be used again.
                let client = new_client(device)?;
                let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
                // SAFETY: `mix` outlives the call.
                unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, mix.0, None) }?;
                let period = default_period(&client, rate);
                (client, period)
            }
        };
        Self::finish(
            device,
            client,
            period,
            (Sample::Float, rate, channels),
            None,
        )
    }

    /// For formats the engine does not speak, Windows converts.
    fn shared_converted(device: &IMMDevice, client: IAudioClient3) -> Result<Self> {
        let format = plain_format();
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        // SAFETY: `format` outlives the call.
        unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, &format, None) }?;
        let period = default_period(&client, FALLBACK_RATE);
        Self::finish(
            device,
            client,
            period,
            (Sample::Float, FALLBACK_RATE, 2),
            None,
        )
    }

    /// Have the device to ourselves. `rate` is what the engine runs at already, if it does.
    fn exclusive(device: &IMMDevice, rate: Option<u32>, trial: Trial) -> Result<Self> {
        let client = new_client(device)?;
        // SAFETY: a plain COM call on a live object.
        let mix = MixFormat(unsafe { client.GetMixFormat() }?).rate_and_channels();
        for format in exclusive_formats(rate, mix) {
            let opened = accepts(&client, format)
                .and_then(|_| open_exclusive(device, format))
                .and_then(|client| Self::finish(device, client, 0, format, Some(trial)));
            match opened {
                Err(e) if e.code() == AUDCLNT_E_UNSUPPORTED_FORMAT => {}
                result => return result,
            }
        }
        Err(Error::from(AUDCLNT_E_UNSUPPORTED_FORMAT))
    }

    /// `trial` belongs to an exclusive stream, `period` to a shared one.
    fn finish(
        device: &IMMDevice,
        client: IAudioClient3,
        period: u32,
        (sample, rate, channels): Format,
        trial: Option<Trial>,
    ) -> Result<Self> {
        let exclusive = trial.is_some();
        let signal = if exclusive {
            Event::ticking()?
        } else {
            let signal = Event::new()?;
            // SAFETY: the client is initialised for event callbacks and `signal` outlives it.
            unsafe { client.SetEventHandle(signal.0) }?;
            signal
        };
        // SAFETY: the client is initialised.
        let (buffer, render) = unsafe { (client.GetBufferSize()?, client.GetService()?) };
        let clock = Clock::new(&client, rate).ok();
        if exclusive && clock.is_none() {
            // Without a clock there is no telling how far ahead to write.
            return Err(Error::from(AUDCLNT_E_UNSUPPORTED_FORMAT));
        }
        let (usual_hns, shortest_hns) = device_periods(&client);
        let usual = (usual_hns as f64 / 1e7 * rate as f64).round().max(1.0) as u32;
        let (period, queue) = match trial {
            Some(mut trial) => {
                // Keep at least one hardware period plus one 1 ms wake-up of headroom.
                let shortest_ms = shortest_hns as f32 / 10_000.0;
                trial.pace = trial.pace.at_least(shortest_ms + 1.0);
                (rate / 1000, Queue::Exclusive(trial))
            }
            None => (period, Queue::Shared(Cushion::new(period, buffer, rate))),
        };
        Ok(Self {
            render,
            clock,
            signal,
            sample,
            buffer,
            queue,
            wanted_fast: exclusive,
            ramp: Ramp::up((FADE_IN_SECS * rate as f32) as u32),
            left: vec![0.0; buffer as usize],
            right: vec![0.0; buffer as usize],
            info: StreamInfo {
                device: device_name(device),
                sample_rate: rate,
                channels,
                period,
                low_latency: period < usual,
                exclusive,
                can_be_exclusive: exclusive,
                speakers: is_speakers(device),
            },
            client,
        })
    }

    /// The delay as measured, once the stream has been running for a second.
    fn measured_ms(&self) -> Option<f32> {
        self.clock.as_ref()?.smoothed.map(|ms| ms as f32)
    }

    /// A first guess at the delay, until it has been measured.
    fn millis(&self) -> f32 {
        match &self.queue {
            Queue::Shared(cushion) => cushion.millis(),
            Queue::Exclusive(trial) => trial.pace.millis(),
        }
    }

    fn play(
        &mut self,
        rig: &mut Rig,
        end: &mut AudioEnd,
        control: &Control,
        gauges: &Gauges,
    ) -> Result<Ended> {
        let epoch = Instant::now();
        let mut deadline = Deadline::new(self.info.period, self.info.sample_rate);
        let mut load = LoadMeter::default();
        self.fill(rig, end, &mut load)?;
        // SAFETY: the client is initialised.
        unsafe { self.client.Start() }?;
        let ended = loop {
            // The first of two signals at once wins. Requests are rare, so they never delay the
            // sound, but a computer that cannot keep up would otherwise never get to them.
            // SAFETY: both handles outlive the wait.
            let woke =
                unsafe { WaitForMultipleObjects(&[control.event.0, self.signal.0], false, 1000) };
            if woke == WAIT_OBJECT_0 {
                if control.stopping() {
                    break Ok(Ended::Stop);
                }
                let fast = control.fast();
                let (come, go) = (fast && !self.wanted_fast, !fast && self.info.exclusive);
                if control.take_reopen() || come || go {
                    break Ok(Ended::Reopen);
                }
                // Refused earlier and no longer wanted: nothing changes for a shared stream.
                self.wanted_fast = fast;
                continue;
            }
            if woke.0 != WAIT_OBJECT_0.0 + 1 {
                // The device stopped asking for sound, for example after the computer slept.
                break Err(Error::from(AUDCLNT_E_DEVICE_INVALIDATED));
            }
            deadline.woke(epoch.elapsed().as_secs_f64());
            let ran_out = self.ran_out();
            let queued = match self.fill(rig, end, &mut load) {
                Ok(queued) => queued,
                Err(e) => break Err(e),
            };
            let now = epoch.elapsed().as_secs_f64();
            let late = deadline.wrote(now, queued);
            // Starting up is always bumpy; judge the stream once it has settled.
            if ran_out.unwrap_or(late) && now > 0.5 {
                gauges.underruns.fetch_add(1, Ordering::Relaxed);
                match &mut self.queue {
                    Queue::Shared(cushion) => cushion.dropout(now),
                    Queue::Exclusive(trial) => {
                        if trial.dropouts.again(now) {
                            trial.pace.slow_down();
                        }
                    }
                }
            }
            if let Some(ms) = self.clock.as_mut().and_then(|c| c.latency_ms(now)) {
                gauges.latency_ms.store(ms.to_bits(), Ordering::Relaxed);
                if let Queue::Exclusive(trial) = &mut self.queue {
                    if !trial.worth_it(now, ms) {
                        break Ok(Ended::NotFaster);
                    }
                }
            }
        };
        if ended.is_ok() {
            let _ = self.fade_out(rig, end, &mut load);
        }
        // SAFETY: stopping a stream that already failed is harmless.
        let _ = unsafe { self.client.Stop() };
        ended
    }

    /// Ease the last of the sound down and let it reach the speakers, so that ending is not a click.
    fn fade_out(&mut self, rig: &mut Rig, end: &mut AudioEnd, load: &mut LoadMeter) -> Result<()> {
        /// More than any device needs to play what it holds.
        const LONGEST: Duration = Duration::from_millis(80);
        let rate = self.info.sample_rate as f32;
        self.ramp
            .down(self.info.period.max((FADE_IN_SECS * rate) as u32));
        let fallback_ms = match &self.queue {
            // Its own cushion, and about two periods inside Windows.
            Queue::Shared(cushion) => cushion.millis() * 3.0,
            Queue::Exclusive(trial) => trial.pace.millis() * 1.5,
        };
        let max_ms = LONGEST.as_secs_f32() * 1000.0;
        let floor_ms = fallback_ms.clamp(0.0, max_ms);
        let delay_ms = self
            .measured_ms()
            .map_or(floor_ms, |ms| ms.clamp(floor_ms, max_ms));
        let delay = Duration::from_secs_f32(delay_ms / 1000.0);
        let start = Instant::now();
        let mut faded = None;
        while start.elapsed() < LONGEST {
            // SAFETY: the handle outlives the wait. A device that has gone away does not hold us up.
            if unsafe { WaitForSingleObject(self.signal.0, 30) } != WAIT_OBJECT_0 {
                break;
            }
            if !self.ramp.silent() {
                self.fill(rig, end, load)?;
                continue;
            }
            // Not from the engine, which should lose no time while nobody hears it.
            self.write_silence()?;
            if faded.get_or_insert_with(Instant::now).elapsed() >= delay {
                break;
            }
        }
        Ok(())
    }

    fn write_silence(&mut self) -> Result<()> {
        let frames = self.room()?.1;
        if frames > 0 {
            // SAFETY: Windows fills the buffer itself when told that it is silent.
            unsafe {
                self.render.GetBuffer(frames)?;
                self.render
                    .ReleaseBuffer(frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            }
            if let Some(clock) = &mut self.clock {
                clock.written += frames as u64;
            }
        }
        Ok(())
    }

    /// Whether the device has played everything it was given, before it is given more. Only asked
    /// of exclusive streams; for shared ones Windows' own timing is the better witness.
    fn ran_out(&mut self) -> Option<bool> {
        match self.queue {
            Queue::Shared(_) => None,
            Queue::Exclusive(_) => self.clock.as_mut()?.ran_out(),
        }
    }

    /// Frames queued already, and how many to add to them.
    fn room(&self) -> Result<(u32, u32)> {
        // SAFETY: the client is initialised.
        let queued = unsafe { self.client.GetCurrentPadding() }?;
        let more = match &self.queue {
            Queue::Shared(cushion) => cushion.frames().saturating_sub(queued),
            Queue::Exclusive(trial) => {
                let ahead = self.clock.as_ref().and_then(Clock::ahead);
                let ahead = ahead.unwrap_or(queued as f64).max(0.0);
                trial
                    .pace
                    .frames(self.info.sample_rate)
                    .saturating_sub(ahead as u32)
            }
        };
        Ok((queued, more.min(self.buffer.saturating_sub(queued))))
    }

    /// Render what there is room for. Returns the frames now queued.
    fn fill(&mut self, rig: &mut Rig, end: &mut AudioEnd, load: &mut LoadMeter) -> Result<u32> {
        let (queued, frames) = self.room()?;
        if frames == 0 {
            return Ok(queued);
        }
        // The delay is that of the last frame, and is measured when all of them have been written.
        let portion = 1000.0 * frames as f32 / self.info.sample_rate as f32;
        end.heard_in(self.measured_ms().unwrap_or_else(|| self.millis()) - portion);
        let (left, right) = (
            &mut self.left[..frames as usize],
            &mut self.right[..frames as usize],
        );
        let started = Instant::now();
        end.render(rig, left, right);
        let load = load.update(
            started.elapsed().as_secs_f64(),
            frames as f64 / self.info.sample_rate as f64,
        );
        rig.engine.set_load(load);
        self.ramp.apply(left, right);
        // SAFETY: `GetBuffer` lends `frames` frames in the stream's own format until
        // `ReleaseBuffer`.
        unsafe {
            let data = self.render.GetBuffer(frames)?;
            self.sample
                .write(left, right, data, self.info.channels as usize);
            self.render.ReleaseBuffer(frames, 0)?;
        }
        if let Some(clock) = &mut self.clock {
            clock.written += frames as u64;
        }
        Ok(queued + frames)
    }
}

/// How samples are stored, frames per second, and channels.
type Format = (Sample, u32, u16);

/// What to offer a device in exclusive mode, best first. The engine's own rate and that of the
/// shared stream come first: going back and forth between the two then keeps the engine, and the
/// song goes on.
fn exclusive_formats(engine: Option<u32>, (mix_rate, mix_channels): (u32, u16)) -> Vec<Format> {
    let mut rates: Vec<u32> = engine.into_iter().collect();
    for rate in [mix_rate, FALLBACK_RATE] {
        if NATIVE_RATES.contains(&rate) && !rates.contains(&rate) {
            rates.push(rate);
        }
    }
    let mut channels = vec![2];
    if mix_channels != 2 && mix_channels > 0 {
        channels.push(mix_channels);
    }
    let mut formats = vec![];
    for rate in rates {
        for channels in &channels {
            formats.extend(Sample::ALL.map(|sample| (sample, rate, *channels)));
        }
    }
    formats
}

/// Ask the driver, without opening anything.
fn accepts(client: &IAudioClient3, (sample, rate, channels): Format) -> Result<()> {
    let format = sample.describe(rate, channels);
    // SAFETY: the format outlives the call, and exclusive mode suggests no alternative.
    unsafe { client.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, &format.Format, None) }.ok()
}

/// Whether fast response is worth offering. When something other than the device itself stands in
/// the way it still is, because then trying it tells the user what to do.
fn can_be_exclusive(device: &IMMDevice, mix: (u32, u16)) -> bool {
    let Ok(client) = new_client(device) else {
        return false;
    };
    let (usual, shortest) = device_periods(&client);
    shortest < usual
        && exclusive_formats(None, mix).into_iter().any(|format| {
            accepts(&client, format)
                .map_or_else(|e| e.code() != AUDCLNT_E_UNSUPPORTED_FORMAT, |_| true)
        })
}

/// Take the device. The buffer is roomy, as how much of it is used is up to us.
fn open_exclusive(device: &IMMDevice, (sample, rate, channels): Format) -> Result<IAudioClient3> {
    const BUFFER: i64 = 400_000;
    let format = sample.describe(rate, channels);
    let start = |client: &IAudioClient3, length: i64| {
        let mode = AUDCLNT_SHAREMODE_EXCLUSIVE;
        // SAFETY: the format outlives the call.
        unsafe { client.Initialize(mode, 0, length, 0, &format.Format, None) }
    };
    let client = new_client(device)?;
    match start(&client, BUFFER) {
        Ok(()) => Ok(client),
        Err(e) if e.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED => {
            // The refusal comes with a size the hardware does like, for a fresh client to use.
            // SAFETY: Windows documents this call for exactly this case.
            let frames = unsafe { client.GetBufferSize() }?;
            let length = (frames as f64 * 1e7 / rate as f64).round() as i64;
            let client = new_client(device)?;
            start(&client, length)?;
            Ok(client)
        }
        Err(e) => Err(e),
    }
}

fn new_client(device: &IMMDevice) -> Result<IAudioClient3> {
    // SAFETY: COM calls on live objects; `properties` outlives the call.
    unsafe {
        let client: IAudioClient3 = device.Activate(CLSCTX_ALL, None)?;
        let properties = AudioClientProperties {
            cbSize: size_of::<AudioClientProperties>() as u32,
            eCategory: AudioCategory_Media,
            ..Default::default()
        };
        // Only a hint, so a driver that refuses it is fine.
        let _ = client.SetClientProperties(&properties);
        Ok(client)
    }
}

/// Initialise with the shortest period the driver offers, or the one another program has fixed.
fn open_low_latency(
    device: &IMMDevice,
    client: IAudioClient3,
    mix: &MixFormat,
) -> Result<(IAudioClient3, u32)> {
    let (mut default, mut step, mut min, mut max) = (0, 0, 0, 0);
    // SAFETY: all pointers are to live values; a client is initialised at most once.
    unsafe {
        client.GetSharedModeEnginePeriod(mix.0, &mut default, &mut step, &mut min, &mut max)?;
        let first =
            client.InitializeSharedAudioStream(AUDCLNT_STREAMFLAGS_EVENTCALLBACK, min, mix.0, None);
        match first {
            Ok(()) => Ok((client, min)),
            Err(e) if e.code() == AUDCLNT_E_ENGINE_PERIODICITY_LOCKED => {
                let client = new_client(device)?;
                let (mut format, mut current) = (std::ptr::null_mut(), 0);
                client.GetCurrentSharedModeEnginePeriod(&mut format, &mut current)?;
                drop(MixFormat(format));
                client.InitializeSharedAudioStream(
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    current,
                    mix.0,
                    None,
                )?;
                Ok((client, current))
            }
            Err(e) => Err(e),
        }
    }
}

/// The usual period of shared streams and the shortest of exclusive ones, in units of 100 ns.
fn device_periods(client: &IAudioClient3) -> (i64, i64) {
    const USUAL: i64 = 100_000;
    let (mut usual, mut shortest) = (0, 0);
    // SAFETY: the pointers are to live values.
    let known = unsafe { client.GetDevicePeriod(Some(&mut usual), Some(&mut shortest)) }.is_ok();
    if known && usual > 0 && shortest > 0 {
        (usual, shortest)
    } else {
        (USUAL, USUAL)
    }
}

/// The ordinary period in frames, 10 ms on nearly every device.
fn default_period(client: &IAudioClient3, rate: u32) -> u32 {
    let secs = device_periods(client).0 as f64 / 1e7;
    (secs * rate as f64).round().max(1.0) as u32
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
        .unwrap_or_else(|| "Speakers".into())
}

/// What Windows calls the shape of a device. A plug for headphones is not always told apart from one for
/// speakers, but the speakers inside a laptop are always called speakers.
fn is_speakers(device: &IMMDevice) -> Option<bool> {
    // SAFETY: COM calls on live objects.
    let form = unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        store.GetValue(&PKEY_AudioEndpoint_FormFactor).ok()?
    };
    let form = EndpointFormFactor(u32::try_from(&form).ok()? as i32);
    match form {
        _ if form == Speakers => Some(true),
        _ if form == Headphones || form == Headset || form == Handset => Some(false),
        _ => None,
    }
}

/// Compares what was written with what has been heard.
struct Clock {
    clock: IAudioClock,
    rate: f64,
    ticks_per_sec: f64,
    /// Frames handed to Windows so far.
    written: u64,
    next: f64,
    smoothed: Option<f64>,
}

impl Clock {
    fn new(client: &IAudioClient3, rate: u32) -> Result<Self> {
        // SAFETY: the client is initialised.
        let clock: IAudioClock = unsafe { client.GetService() }?;
        let ticks = unsafe { clock.GetFrequency() }?.max(1);
        Ok(Self {
            clock,
            rate: rate as f64,
            ticks_per_sec: ticks as f64,
            written: 0,
            next: 1.0,
            smoothed: None,
        })
    }

    /// Frames heard so far.
    fn heard(&self) -> Option<f64> {
        let mut position = 0;
        // SAFETY: the pointer is to a live value.
        unsafe { self.clock.GetPosition(&mut position, None) }.ok()?;
        Some(position as f64 / self.ticks_per_sec * self.rate)
    }

    /// Frames written but not heard yet.
    fn ahead(&self) -> Option<f64> {
        Some(self.written as f64 - self.heard()?)
    }

    /// True once each time everything written has been heard.
    fn ran_out(&mut self) -> Option<bool> {
        let heard = self.heard()?;
        let empty = heard > 0.0 && heard >= self.written as f64;
        if empty {
            // Some devices count on while they have nothing to play. Catch up with them.
            self.written = heard.ceil() as u64;
        }
        Some(empty)
    }

    /// Milliseconds between writing a frame and hearing it, measured a few times a second.
    fn latency_ms(&mut self, now: f64) -> Option<f32> {
        if now < self.next {
            return None;
        }
        self.next = now + 0.2;
        let ms = self.ahead()? / self.rate * 1000.0;
        if !(0.0..1000.0).contains(&ms) {
            return None;
        }
        let smoothed = self.smoothed.map_or(ms, |s| s + (ms - s) * 0.2);
        self.smoothed = Some(smoothed);
        Some(smoothed as f32)
    }
}

/// When Windows gives a reason that nobody can do anything about.
const NOT_STARTED: &str = "Windows could not start the sound. Try again, or restart the computer.";

/// What went wrong and what to do about it.
fn plain_words(e: &Error) -> String {
    const NOT_FOUND: HRESULT = HRESULT(0x8007_0490_u32 as i32);
    let known = match e.code() {
        NOT_FOUND => "No speakers or headphones were found. Plug some in, or switch them on in the Windows sound settings.",
        AUDCLNT_E_DEVICE_IN_USE | AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => {
            "Another program is using the speakers all by itself. Close it, then try again."
        }
        AUDCLNT_E_DEVICE_INVALIDATED | AUDCLNT_E_RESOURCES_INVALIDATED => "The speakers or headphones were disconnected.",
        AUDCLNT_E_SERVICE_NOT_RUNNING => "The Windows audio service is not running. Restarting the computer usually helps.",
        E_ACCESSDENIED => "Windows did not allow access to the speakers.",
        code => {
            // A number helps nobody who wants to play, only whoever looks for the reason.
            eprintln!("Windows could not start the sound: error {:08X}", code.0);
            NOT_STARTED
        }
    };
    known.into()
}

impl From<&Error> for Refusal {
    fn from(e: &Error) -> Self {
        match e.code() {
            AUDCLNT_E_UNSUPPORTED_FORMAT | AUDCLNT_E_INVALID_DEVICE_PERIOD => Self::Unsupported,
            AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => Self::Forbidden,
            AUDCLNT_E_DEVICE_IN_USE => Self::Busy,
            code => Self::Other(code.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_can_stay_when_fast_response_comes_and_goes() {
        let rates = |engine, mix| -> Vec<u32> {
            let mut rates: Vec<u32> = exclusive_formats(engine, mix).iter().map(|f| f.1).collect();
            rates.dedup();
            rates
        };
        assert_eq!(rates(Some(44_100), (48_000, 2)), [44_100, 48_000]);
        assert_eq!(rates(None, (44_100, 2)), [44_100, 48_000]);
        assert_eq!(
            rates(None, (192_000, 2)),
            [48_000],
            "too fast for the engine"
        );
        let first = exclusive_formats(None, (48_000, 4))[0];
        assert_eq!(first, (Sample::Int24In32, 48_000, 2));
    }

    #[test]
    fn refusals_are_told_apart() {
        for (code, refusal) in [
            (AUDCLNT_E_UNSUPPORTED_FORMAT, Refusal::Unsupported),
            (AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED, Refusal::Forbidden),
            (AUDCLNT_E_DEVICE_IN_USE, Refusal::Busy),
            (HRESULT(-5), Refusal::Other(-5)),
        ] {
            assert_eq!(Refusal::from(&Error::from(code)), refusal);
        }
    }

    #[test]
    fn a_fast_stream_must_be_faster_than_sharing() {
        let mut slow = Trial::new(Pace::default(), Some(28.0));
        assert!(slow.worth_it(1.0, 100.0), "too early to tell");
        assert!(!slow.worth_it(1.6, 100.0));
        let mut same = Trial::new(Pace::default(), None);
        assert!(!same.worth_it(1.6, 26.0), "nobody feels 2 ms");
        let mut good = Trial::new(Pace::default(), Some(28.0));
        assert!(good.worth_it(1.6, 8.0));
        assert!(
            good.worth_it(60.0, 90.0),
            "one bad reading later on does not end it"
        );
        let mut beats_low_latency = Trial::new(Pace::default(), Some(10.0));
        assert!(beats_low_latency.worth_it(1.6, 4.5));
    }

    #[test]
    fn device_memory_keeps_devices_apart() {
        let mut memory = Memory::default();
        let mut slower = Pace::default();
        slower.slow_down();
        slower.slow_down();
        memory.record_pace(Some("usb"), slower);
        memory.record_shared(Some("usb"), 10.0);
        memory.forbid_fast(Some("usb"));

        let speakers = memory.get(Some("speakers"));
        assert_eq!(speakers.pace, Pace::default());
        assert_eq!(speakers.shared_ms, None);
        assert!(!speakers.cannot_be_fast);

        let mut trial = Trial::new(speakers.pace, speakers.shared_ms);
        assert!(
            trial.worth_it(1.6, 8.0),
            "another device's low shared delay must not reject speakers"
        );

        let usb = memory.get(Some("usb"));
        assert_eq!(usb.pace, slower);
        assert_eq!(usb.shared_ms, Some(10.0));
        assert!(usb.cannot_be_fast);
    }

    #[test]
    fn errors_are_in_plain_words() {
        for code in [
            AUDCLNT_E_DEVICE_IN_USE,
            AUDCLNT_E_DEVICE_INVALIDATED,
            HRESULT(-5),
        ] {
            let text = plain_words(&Error::from(code));
            assert!(text.ends_with('.') && !text.contains("HRESULT"), "{text}");
            assert!(!text.contains(|c: char| c.is_ascii_digit()), "{text}");
        }
    }
}
