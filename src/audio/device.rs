//! Windows' microphones and speakers (WASAPI, in shared mode). Windows converts between the format
//! of a device and ours.
//!
//! COM is started on each thread that uses it, and no COM object leaves its thread. Every wait has
//! an end, because a device that is unplugged may never signal again.

use super::{
    listen::{Device, Devices, Side, Source},
    wav::Pcm,
};
use std::{
    marker::PhantomData,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::mpsc::{SyncSender, sync_channel},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{ERROR_TIMEOUT, HANDLE, PROPERTYKEY, RPC_E_CHANGED_MODE},
    Media::Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIO_EFFECT_STATE_ON,
        AudioCategory_Communications, AudioClientProperties, DEVICE_STATE, DEVICE_STATE_ACTIVE,
        EDataFlow, ERole, IAudioCaptureClient, IAudioClient, IAudioClient2, IAudioEffectsManager,
        IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
        IMMNotificationClient_Impl, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX, eCapture,
        eConsole, eRender,
    },
    System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize, STGM_READ,
    },
};
use windows::core::{Error, GUID, HSTRING, Interface, PCWSTR, Result as Com, implement};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// PKEY_Device_FriendlyName, "Microphone (USB Audio Device)". The feature of the `windows` crate that
/// has it brings a lot along.
const NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
/// AUDIO_EFFECT_TYPE_ACOUSTIC_ECHO_CANCELLATION, left out for the same reason.
const ECHO_CANCELLATION: GUID = GUID::from_u128(0x6f64adbe_8211_11e2_8c70_2c27d7f001fa);
/// 0.2 seconds, in the 100 ns that WASAPI counts in. A thread that is held up that long loses nothing.
const BUFFER: i64 = 2_000_000;

/// Balances COM on this thread. A thread that already uses COM in the other mode works too, but
/// that start was not ours to undo.
pub struct Apartment {
    ours: bool,
    /// Keeps the guard on its thread, where the stop belongs.
    _thread: PhantomData<*const ()>,
}
impl Apartment {
    pub fn enter() -> Com<Self> {
        // SAFETY: a start that succeeds is undone once, on drop, on this thread.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if result != RPC_E_CHANGED_MODE {
            result.ok()?;
        }
        Ok(Self {
            ours: result.is_ok(),
            _thread: PhantomData,
        })
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.ours {
            // SAFETY: balances the start above.
            unsafe { CoUninitialize() };
        }
    }
}

/// Windows has no text for the errors of its audio engine.
pub fn problem(error: &Error) -> String {
    if error.code() == AUDCLNT_E_DEVICE_IN_USE {
        return "Another program has it to itself".into();
    }
    let text = error.message();
    if text.trim().is_empty() {
        error.code().to_string()
    } else {
        text
    }
}

fn enumerator(_: &Apartment) -> Com<IMMDeviceEnumerator> {
    // SAFETY: COM is ready on this thread, which the guard proves.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn id(device: &IMMDevice) -> Com<String> {
    // SAFETY: Windows gives us a string that ends in a zero, which we copy and then free once.
    unsafe {
        let text = device.GetId()?;
        let id = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.as_ptr().cast()));
        Ok(id)
    }
}
fn name(device: &IMMDevice) -> Com<String> {
    // SAFETY: a plain call on an interface that is alive. The value frees itself.
    let value = unsafe { device.OpenPropertyStore(STGM_READ)?.GetValue(&NAME)? };
    Ok(value.to_string())
}
fn side(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Com<Side> {
    let mut devices = vec![];
    // SAFETY: plain calls on interfaces that are alive.
    let default = unsafe {
        let list = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            // One that fails, or is unplugged just now, does not hide the others.
            if let Ok(device) = list.Item(i)
                && let (Ok(id), Ok(name)) = (id(&device), name(&device))
                && !name.is_empty()
            {
                devices.push(Device { id, name });
            }
        }
        // An error when there is no device at all.
        all.GetDefaultAudioEndpoint(flow, eConsole)
    };
    Ok(Side {
        devices,
        default: default.and_then(|device| id(&device)).ok(),
    })
}
/// The devices that are plugged in. No device is opened for this.
pub fn list() -> Com<Devices> {
    let apartment = Apartment::enter()?;
    let all = enumerator(&apartment)?;
    Ok(Devices {
        inputs: side(&all, eCapture)?,
        outputs: side(&all, eRender)?,
    })
}

/// Windows calls this from its own threads and must not be held up, so it only leaves a note. One
/// note is enough, however many changes there are.
#[implement(IMMNotificationClient)]
struct Changes(SyncSender<()>);
impl Changes {
    fn note(&self) -> Com<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Changes_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Com<()> {
        self.note()
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Com<()> {
        self.note()
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Com<()> {
        self.note()
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Com<()> {
        self.note()
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Com<()> {
        // Devices have many properties. The name is made of those in this group.
        if key.fmtid == NAME.fmtid {
            return self.note();
        }
        Ok(())
    }
}
/// Calls `changed` now, after each change of the devices, and every half minute in case Windows
/// can't tell us about changes. Ends when it answers false.
pub fn watch(changed: impl Fn() -> bool + Send + 'static) {
    std::thread::spawn(move || {
        let (sender, notes) = sync_channel(1);
        let client: IMMNotificationClient = Changes(sender).into();
        let apartment = Apartment::enter();
        let all = apartment.as_ref().ok().and_then(|a| enumerator(a).ok());
        if let Some(all) = &all {
            // SAFETY: Windows keeps a reference to the client until it is unregistered below.
            let _ = unsafe { all.RegisterEndpointNotificationCallback(&client) };
        }
        while changed() {
            if notes.recv_timeout(Duration::from_secs(30)).is_ok() {
                // One plug is a burst of changes. Wait until it is over.
                let end = Instant::now() + Duration::from_secs(2);
                while Instant::now() < end && notes.recv_timeout(Duration::from_millis(300)).is_ok()
                {
                }
            }
        }
        if let Some(all) = &all {
            // SAFETY: the same client as above. An error means that it wasn't registered.
            let _ = unsafe { all.UnregisterEndpointNotificationCallback(&client) };
        }
        // COM objects have to go before COM does.
        drop((client, all));
        drop(apartment);
    });
}

fn format(rate: u32, channels: u16) -> WAVEFORMATEX {
    let frame = channels * 2;
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: channels,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * u32::from(frame),
        nBlockAlign: frame,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}
fn device(all: &IMMDeviceEnumerator, flow: EDataFlow, id: Option<&str>) -> Com<IMMDevice> {
    // SAFETY: plain calls, with a string that lives until the end of the statement.
    unsafe {
        match id {
            Some(id) => all.GetDevice(&HSTRING::from(id)),
            None => all.GetDefaultAudioEndpoint(flow, eConsole),
        }
    }
}

/// Windows signals this when a stream has or wants samples.
struct Signal(OwnedHandle);
impl Signal {
    fn new() -> Com<Self> {
        // SAFETY: an event without a name or security attributes, which resets itself.
        let handle = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if handle.is_null() {
            return Err(Error::from_thread());
        }
        // SAFETY: the handle is valid and nobody else closes it.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }
    /// Returns after a tenth of a second at the latest. The caller looks for itself what is there.
    fn wait(&self) {
        // SAFETY: the handle is open as long as this lives.
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), 100) };
    }
}
/// A running stream. Fields are dropped in this order: the stream lets go of the event before it is
/// closed, and COM ends last.
struct Stream {
    client: IAudioClient,
    signal: Signal,
    _apartment: Apartment,
}
impl Stream {
    fn open(
        flow: EDataFlow,
        id: Option<&str>,
        format: &WAVEFORMATEX,
        prepare: impl FnOnce(&IAudioClient),
    ) -> Com<Self> {
        let apartment = Apartment::enter()?;
        let device = device(&enumerator(&apartment)?, flow, id)?;
        let signal = Signal::new()?;
        // SAFETY: COM is ready on this thread. The format lives through the call that reads it, and
        // the event outlives the client, see the order of the fields.
        let client = unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            prepare(&client);
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                BUFFER,
                0,
                format,
                None,
            )?;
            client.SetEventHandle(HANDLE(signal.0.as_raw_handle()))?;
            client
        };
        Ok(Self {
            client,
            signal,
            _apartment: apartment,
        })
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: a plain call. It fails when the device is gone, and then there is nothing to stop.
        let _ = unsafe { self.client.Stop() };
    }
}

pub struct Microphone {
    // Before the stream, which ends COM.
    samples: IAudioCaptureClient,
    stream: Stream,
}
impl Microphone {
    pub fn open(id: Option<&str>) -> Com<Self> {
        // As a call, so that Windows' own echo cancellation keeps the game out of the microphone,
        // as the browser did it. A device that can't is still a microphone.
        let stream = Stream::open(eCapture, id, &format(16000, 1), |client| {
            let properties = AudioClientProperties {
                cbSize: size_of::<AudioClientProperties>() as u32,
                eCategory: AudioCategory_Communications,
                ..Default::default()
            };
            if let Ok(client) = client.cast::<IAudioClient2>() {
                // SAFETY: the struct says its own size and lives through the call.
                let _ = unsafe { client.SetClientProperties(&properties) };
            }
        })?;
        let _ = cancel_echo(&stream.client);
        // SAFETY: plain calls on a client that is initialized.
        let samples = unsafe {
            let samples = stream.client.GetService()?;
            stream.client.Start()?;
            samples
        };
        Ok(Self { samples, stream })
    }
}
/// Windows 11 can say which effects a stream has. Where echo cancellation is there but off, turn it
/// on. Older versions have no such service.
fn cancel_echo(client: &IAudioClient) -> Com<()> {
    // SAFETY: Windows gives us an array of `count` effects, which we only read and free once.
    unsafe {
        let effects: IAudioEffectsManager = client.GetService()?;
        let (mut list, mut count) = (std::ptr::null_mut(), 0);
        effects.GetAudioEffects(&mut list, &mut count)?;
        if list.is_null() {
            return Ok(());
        }
        let found = std::slice::from_raw_parts(list, count as usize)
            .iter()
            .any(|e| {
                e.id == ECHO_CANCELLATION
                    && e.canSetState.as_bool()
                    && e.state != AUDIO_EFFECT_STATE_ON
            });
        CoTaskMemFree(Some(list.cast()));
        if found {
            effects.SetAudioEffectState(ECHO_CANCELLATION, AUDIO_EFFECT_STATE_ON)?;
        }
    }
    Ok(())
}
impl Source for Microphone {
    fn read(&mut self, out: &mut Vec<i16>) -> crate::Result<()> {
        self.stream.signal.wait();
        // Also asked when nothing was signalled, since this is what fails when the device is gone.
        // SAFETY: a buffer holds `frames` samples of one channel, 16 bits each, and is ours until
        // it is given back, which is done once for each that we got.
        let result = unsafe {
            (|| {
                while self.samples.GetNextPacketSize()? > 0 {
                    let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                    self.samples
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    // Nothing after all. Then there is nothing to give back.
                    if frames == 0 {
                        break;
                    }
                    let count = frames as usize;
                    if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                        out.resize(out.len() + count, 0);
                    } else {
                        out.extend(std::slice::from_raw_parts(data.cast::<i16>(), count));
                    }
                    self.samples.ReleaseBuffer(frames)?;
                }
                Com::Ok(())
            })()
        };
        result.map_err(|e| problem(&e))
    }
}

/// Plays it on the speaker with this id, or on the default one, and returns when it was heard.
pub fn play(id: Option<&str>, sound: &Pcm) -> Com<()> {
    let channels = usize::from(sound.channels);
    if channels == 0 || sound.samples.len() < channels {
        return Ok(());
    }
    let seconds = (sound.samples.len() / channels) as f64 / f64::from(sound.rate);
    let stream = Stream::open(eRender, id, &format(sound.rate, sound.channels), |_| {})?;
    let client = &stream.client;
    // SAFETY: plain calls on a client that is initialized. The output is dropped before the
    // stream, which is declared first.
    let (output, size): (IAudioRenderClient, u32) =
        unsafe { (client.GetService()?, client.GetBufferSize()?) };
    let mut left = &sound.samples[..];
    let mut fill = || -> Com<bool> {
        // SAFETY: Windows gives us room for `frames` frames, no more than are free. The samples are
        // whole frames of the same format, and don't overlap with it.
        unsafe {
            let waiting = client.GetCurrentPadding()?;
            let frames = (size.saturating_sub(waiting) as usize).min(left.len() / channels);
            if frames > 0 {
                let (now, later) = left.split_at(frames * channels);
                let room = output.GetBuffer(frames as u32)?;
                std::ptr::copy_nonoverlapping(now.as_ptr(), room.cast(), now.len());
                output.ReleaseBuffer(frames as u32, 0)?;
                left = later;
            }
            Ok(frames > 0 || waiting > 0)
        }
    };
    fill()?;
    // SAFETY: a plain call.
    unsafe { client.Start()? };
    // A speaker that stops taking samples must not keep us deaf.
    let end = Instant::now() + Duration::from_secs_f64(seconds + 5.);
    while fill()? {
        if Instant::now() > end {
            let code = ERROR_TIMEOUT.to_hresult();
            return Err(Error::new(code, "The speaker doesn't respond"));
        }
        stream.signal.wait();
    }
    // The last samples have left our buffer, but not the device's yet.
    // SAFETY: a plain call.
    let latency = unsafe { client.GetStreamLatency() }.unwrap_or(0);
    std::thread::sleep(Duration::from_nanos(
        latency.clamp(0, 5_000_000) as u64 * 100,
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only lists. Nothing is opened, so this is fine to run anywhere.
    #[test]
    fn devices_are_listed_with_names_and_a_default_among_them() {
        // A machine without Windows' audio service has none.
        let Ok(devices) = list() else { return };
        for side in [&devices.inputs, &devices.outputs] {
            assert!(side.devices.iter().all(|d| !d.id.is_empty()));
            assert_eq!(side.names().len(), side.devices.len());
            assert!(!side.names().contains(&String::new()));
            if side.default.is_some() {
                assert_ne!(side.default_name(), "");
            }
        }
        assert_eq!(list().unwrap(), devices, "ids stay the same");
    }
    #[test]
    fn listing_works_whatever_com_mode_the_thread_has() {
        use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;
        std::thread::spawn(|| {
            // SAFETY: balanced below, on the same thread.
            let started = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            assert!(started.is_ok());
            for _ in 0..2 {
                assert_eq!(
                    list().is_ok(),
                    enumerator(&Apartment::enter().unwrap()).is_ok()
                );
            }
            // SAFETY: as above.
            unsafe { CoUninitialize() };
        })
        .join()
        .unwrap();
    }
    #[test]
    fn watching_ends_when_nobody_wants_it() {
        let (sender, calls) = std::sync::mpsc::channel();
        watch(move || sender.send(()).is_err());
        assert!(calls.recv_timeout(Duration::from_secs(20)).is_ok());
        // The thread, and with it the closure, is gone.
        assert_eq!(
            calls.recv_timeout(Duration::from_secs(20)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        );
    }
    #[test]
    fn errors_are_never_empty() {
        for code in [0x88890004_u32, 0x8889000A, 0x80070005] {
            assert!(
                !problem(&Error::from_hresult(windows::core::HRESULT(code as i32)))
                    .trim()
                    .is_empty()
            );
        }
    }
}
