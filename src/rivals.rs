//! Other programs on this PC that take voice commands for VRChat. Two of them answering the same
//! words flip a toggle twice, so only one may listen. Programs that know the claim described in
//! docs/voice-owner.md settle it between them. The few known ones that do not are found among the
//! programs that Windows says are recording.
use crate::ports;
use std::sync::Mutex;

const CLAIM: &str = r"Local\VRChatVoiceCommands";
/// Only these are ever reported. Discord or VRChat using the microphone is nobody's business.
const KNOWN: [(&str, &str); 2] = [
    ("vrcxd-agent.exe", "VRCXD's PC agent"),
    // The Python edition. A second Rust edition is met by the claim.
    ("V2OSC.exe", "Another V2OSC"),
];

/// The Python edition's own name for it, so that the two don't run together either.
const INSTANCE: &str = "V2OSC-single-instance";

/// Windows closes the handle when this process ends in any way, so a crash releases the claim.
static HELD: Mutex<Option<system::Claim>> = Mutex::new(None);
/// Kept until this process ends.
static ONLY: Mutex<Option<system::Claim>> = Mutex::new(None);

/// Whether this is the only V2OSC of the user. Two would write over each other's settings and
/// answer the same avatar.
pub fn only_copy() -> bool {
    let test = std::env::var("V2OSC_TEST_INSTANCE").unwrap_or_default();
    let mut held = ONLY.lock().unwrap_or_else(|e| e.into_inner());
    alone(&mut held, &instance(&test))
}
/// tests/migration.ps1 runs beside the user's own V2OSC, with a profile and ports of its own.
fn instance(test: &str) -> String {
    if test.is_empty() {
        INSTANCE.into()
    } else {
        format!("{INSTANCE}-test-{test}")
    }
}
fn alone(held: &mut Option<system::Claim>, name: &str) -> bool {
    match system::claim(name) {
        Ok(None) => false,
        Ok(taken) => {
            *held = taken;
            true
        }
        // Better two than none.
        Err(()) => true,
    }
}

/// Takes or keeps the claim while listening and gives it up otherwise. Names the program that
/// should have the voice commands instead, in which case the claim is not held. With `anyway`
/// nothing is refused, and the claim is still taken when it is free.
pub fn rivals(listening: bool, anyway: bool) -> Option<String> {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    settle(&mut held, CLAIM, listening, anyway, on_microphone, || {
        holder(&running())
    })
}

fn settle(
    held: &mut Option<system::Claim>,
    claim: &str,
    listening: bool,
    anyway: bool,
    on_microphone: impl Fn() -> Option<String>,
    holder: impl Fn() -> String,
) -> Option<String> {
    if !listening {
        *held = None;
        return None;
    }
    if !anyway && let Some(rival) = on_microphone() {
        *held = None;
        return Some(rival);
    }
    if held.is_none() {
        // Someone else's failed attempt keeps the name alive for an instant.
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            match system::claim(claim) {
                Ok(None) => {}
                Ok(taken) => {
                    *held = taken;
                    return None;
                }
                // Without a working claim, listening goes on as if there were none.
                Err(()) => return None,
            }
        }
        if !anyway {
            return Some(holder());
        }
    }
    None
}

struct Running {
    pid: u32,
    name: String,
    /// Unknown when Windows refuses to tell.
    path: Option<String>,
}

fn label(program: &str) -> Option<&'static str> {
    KNOWN
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(program))
        .map(|(_, label)| *label)
}
/// A known program that is among the recording processes. A V2OSC.exe at our own path is a second
/// copy of this edition, which the claim settles.
fn active(recording: &[u32], running: &[Running], own: &str) -> Option<&'static str> {
    running
        .iter()
        .filter(|p| p.pid != std::process::id() && recording.contains(&p.pid))
        .filter(|p| {
            p.path
                .as_ref()
                .is_none_or(|path| path.to_lowercase() != own.to_lowercase())
        })
        .find_map(|p| label(&p.name))
}
fn on_microphone() -> Option<String> {
    let running = running();
    if running.is_empty() {
        return None;
    }
    let recording = system::recording().unwrap_or_default();
    let own = std::env::current_exe().unwrap_or_default();
    active(&recording, &running, &own.to_string_lossy()).map(Into::into)
}
/// The claim does not say who has it. With one known program running, that is the likely one.
fn holder(running: &[Running]) -> String {
    let mut found: Vec<_> = running
        .iter()
        .filter(|p| p.pid != std::process::id())
        .filter_map(|p| label(&p.name))
        .collect();
    found.sort_unstable();
    found.dedup();
    match found[..] {
        [one] => format!(
            "Another program (probably {})",
            one.replace("Another", "another")
        ),
        _ => "Another program".into(),
    }
}
/// The known programs that run now.
fn running() -> Vec<Running> {
    ports::processes()
        .into_iter()
        .filter(|(_, name)| label(name).is_some())
        .map(|(pid, name)| Running {
            pid,
            name,
            path: system::path(pid),
        })
        .collect()
}

/// The program that has this UDP port on 127.0.0.1.
pub fn udp_owner(port: u16) -> Option<String> {
    let pid = bound(&system::udp_table(), port)?;
    ports::processes()
        .into_iter()
        .find(|(id, _)| *id == pid)
        .map(|(_, name)| name)
}
/// Reads a MIB_UDPTABLE_OWNER_PID: a row count, then rows of address, port and owner.
fn bound(table: &[u32], port: u16) -> Option<u32> {
    let (&count, rows) = table.split_first()?;
    rows.as_chunks::<3>()
        .0
        .iter()
        .take(count as usize)
        .find(|row| {
            let address = std::net::Ipv4Addr::from(row[0].to_ne_bytes());
            (address.is_loopback() || address.is_unspecified())
                && u16::from_be(row[1] as u16) == port
        })
        .map(|row| row[2])
}

#[cfg(windows)]
mod system {
    use crate::audio::device::Apartment;
    use std::ptr::null;
    use windows::Win32::{
        Media::Audio::{
            AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
            IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
        },
        System::Com::{CLSCTX_ALL, CoCreateInstance},
    };
    use windows::core::{Interface, Result as Com};
    use windows_sys::Win32::{
        Foundation::{
            CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_INSUFFICIENT_BUFFER,
            ERROR_SUCCESS, GetLastError, HANDLE,
        },
        NetworkManagement::IpHelper::{GetExtendedUdpTable, UDP_TABLE_OWNER_PID},
        Networking::WinSock::AF_INET,
        System::Threading::{
            CreateMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// The claim is that the named object exists, not that a thread owns the mutex: ownership
    /// would belong to whichever pool thread ran the command.
    pub struct Claim(HANDLE);
    // SAFETY: a handle may be used and closed from any thread.
    unsafe impl Send for Claim {}
    impl Drop for Claim {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and is closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }
    /// None when another program has it.
    pub fn claim(name: &str) -> Result<Option<Claim>, ()> {
        let name = wide(name);
        // SAFETY: the name ends in a zero, and the last error is read before any other call.
        let (handle, error) = unsafe { (CreateMutexW(null(), 0, name.as_ptr()), GetLastError()) };
        if handle.is_null() {
            // A program run as administrator holds it, and we may not even open it.
            return if error == ERROR_ACCESS_DENIED {
                Ok(None)
            } else {
                Err(())
            };
        }
        let claim = Claim(handle);
        Ok((error != ERROR_ALREADY_EXISTS).then_some(claim))
    }

    /// The processes that are recording from any microphone. This asks for the session list only,
    /// never for an audio client, so no microphone is opened.
    pub fn recording() -> Com<Vec<u32>> {
        // Declared first, so it outlives every COM object here.
        let _apartment = Apartment::enter()?;
        let mut found = vec![];
        // SAFETY: COM is ready on this thread for all of these calls.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            for i in 0..devices.GetCount()? {
                // A device that fails, or is unplugged just now, does not hide the others.
                let _ = devices.Item(i).and_then(|d| sessions(&d, &mut found));
            }
        }
        Ok(found)
    }
    /// # Safety
    /// COM must be ready on this thread.
    unsafe fn sessions(device: &IMMDevice, found: &mut Vec<u32>) -> Com<()> {
        // SAFETY: as promised by the caller.
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let list = manager.GetSessionEnumerator()?;
            for i in 0..list.GetCount()? {
                let Ok(session) = list.GetSession(i) else {
                    continue;
                };
                if session.GetState() == Ok(AudioSessionStateActive)
                    && let Ok(pid) = session
                        .cast::<IAudioSessionControl2>()
                        .and_then(|s| s.GetProcessId())
                {
                    found.push(pid);
                }
            }
        }
        Ok(())
    }

    pub fn path(pid: u32) -> Option<String> {
        // SAFETY: the size matches the buffer, and the handle is closed once, here.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut path = vec![0u16; 32768];
            let mut length = path.len() as u32;
            let known = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) != 0;
            CloseHandle(handle);
            known.then(|| String::from_utf16_lossy(&path[..length as usize]))
        }
    }

    pub fn udp_table() -> Vec<u32> {
        // u32 keeps the buffer aligned for the table, which is made of DWORDs only.
        let mut table: Vec<u32> = vec![];
        // The table can grow between the call that gives its size and the one that fills it.
        for _ in 0..8 {
            let mut size = (table.len() * size_of::<u32>()) as u32;
            // SAFETY: the buffer holds `size` writable bytes.
            let status = unsafe {
                GetExtendedUdpTable(
                    table.as_mut_ptr().cast(),
                    &mut size,
                    0,
                    AF_INET as u32,
                    UDP_TABLE_OWNER_PID,
                    0,
                )
            };
            match status {
                ERROR_SUCCESS => return table,
                ERROR_INSUFFICIENT_BUFFER => table.resize(size as usize / 4 + 64, 0),
                _ => break,
            }
        }
        vec![]
    }
}

#[cfg(not(windows))]
mod system {
    pub struct Claim;
    pub fn claim(_: &str) -> Result<Option<Claim>, ()> {
        Err(())
    }
    pub fn recording() -> Result<Vec<u32>, ()> {
        Ok(vec![])
    }
    pub fn path(_: u32) -> Option<String> {
        None
    }
    pub fn udp_table() -> Vec<u32> {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AGENT: &str = r"C:\Tools\vrcxd-agent.exe";
    const OWN: &str = r"C:\Apps\V2OSC\v2osc.exe";

    fn runs(pid: u32, path: &str) -> Running {
        Running {
            pid,
            name: path.rsplit('\\').next().unwrap().into(),
            path: Some(path.into()),
        }
    }

    // Windows process ids are multiples of four, so these are never our own.
    #[test]
    fn a_known_program_counts_only_while_it_records() {
        let agent = Some("VRCXD's PC agent");
        let now = [runs(1, AGENT), runs(2, r"D:\VRCXD-AGENT.EXE")];
        assert_eq!(active(&[1], &now, OWN), agent);
        assert_eq!(active(&[9, 2], &now, OWN), agent);
        assert_eq!(active(&[], &now, OWN), None);
        assert_eq!(active(&[9], &now, OWN), None);
        assert_eq!(active(&[1], &[], OWN), None);
        let hidden = Running {
            path: None,
            ..runs(1, AGENT)
        };
        assert_eq!(active(&[1], &[hidden], OWN), agent);
    }
    #[test]
    fn other_programs_and_our_own_are_never_reported() {
        for path in [r"C:\Discord\Discord.exe", r"C:\my-vrcxd-agent.exe", OWN] {
            assert_eq!(active(&[1], &[runs(1, path)], OWN), None);
        }
        let me = std::process::id();
        assert_eq!(active(&[me], &[runs(me, AGENT)], OWN), None);
        // The Python edition has our file name in another folder.
        let python = runs(1, r"C:\Programs\V2OSC\V2OSC.exe");
        assert_eq!(active(&[1], &[python], OWN), Some("Another V2OSC"));
    }
    #[test]
    fn the_holder_is_guessed_only_when_one_known_program_runs() {
        let v2osc = r"D:\V2OSC.exe";
        assert_eq!(holder(&[]), "Another program");
        assert_eq!(
            holder(&[runs(1, AGENT), runs(1, AGENT)]),
            "Another program (probably VRCXD's PC agent)"
        );
        assert_eq!(
            holder(&[runs(1, v2osc)]),
            "Another program (probably another V2OSC)"
        );
        assert_eq!(holder(&[runs(1, v2osc), runs(1, AGENT)]), "Another program");
    }
    #[test]
    fn udp_rows_are_read_in_host_order() {
        let row = |ip: [u8; 4], port: u16, pid| [u32::from_ne_bytes(ip), port.to_be() as u32, pid];
        let mut table = vec![3];
        table.extend(row([192, 168, 1, 5], 9001, 1));
        table.extend(row([127, 0, 0, 1], 9002, 2));
        table.extend(row([0, 0, 0, 0], 9001, 3));
        // Past the count: left over from a larger read.
        table.extend(row([127, 0, 0, 1], 9003, 4));
        assert_eq!(bound(&table, 9001), Some(3));
        assert_eq!(bound(&table, 9002), Some(2));
        assert_eq!(bound(&table, 9003), None);
        assert_eq!(bound(&[], 9001), None);
    }

    #[cfg(windows)]
    mod windows {
        use super::super::*;
        use std::{
            process::{Command, Stdio},
            time::{Duration, Instant},
        };

        fn unique(test: &str) -> String {
            format!(r"Local\V2OSC-test-{}-{test}", std::process::id())
        }
        fn ask(held: &mut Option<system::Claim>, name: &str, listening: bool) -> Option<String> {
            settle(held, name, listening, false, || None, || "Holder".into())
        }

        #[test]
        fn one_program_listens_at_a_time() {
            let name = unique("claim");
            let (mut a, mut b) = (None, None);
            assert_eq!(ask(&mut a, &name, true), None);
            assert_eq!(ask(&mut a, &name, true), None, "asking again keeps it");
            assert_eq!(ask(&mut b, &name, true).as_deref(), Some("Holder"));
            assert!(b.is_none());
            ask(&mut a, &name, false);
            assert!(a.is_none());
            assert_eq!(ask(&mut b, &name, true), None);
            assert_eq!(ask(&mut a, &name, true).as_deref(), Some("Holder"));
        }
        #[test]
        fn a_program_on_the_microphone_ends_our_claim_unless_overridden() {
            let name = unique("detected");
            let heard = || Some("Agent".to_string());
            let mut held = None;
            assert_eq!(ask(&mut held, &name, true), None);
            let rival = settle(&mut held, &name, true, false, heard, String::new);
            assert_eq!(rival.as_deref(), Some("Agent"));
            assert!(held.is_none());
            assert_eq!(
                settle(&mut held, &name, true, true, heard, String::new),
                None
            );
            assert!(held.is_some());
            let mut second = None;
            assert_eq!(
                settle(&mut second, &name, true, true, heard, String::new),
                None
            );
            assert!(second.is_none(), "an override does not take it from others");
        }
        #[test]
        fn only_one_copy_runs_unless_its_name_differs() {
            let name = |copy: &str| instance(&format!("{copy}-{}", std::process::id()));
            let (name, other) = (name("copy"), name("other"));
            assert_eq!(instance(""), "V2OSC-single-instance");
            assert!(name.starts_with("V2OSC-single-instance-test-"));
            let (mut first, mut second) = (None, None);
            assert!(alone(&mut first, &name));
            assert!(!alone(&mut second, &name));
            assert!(alone(&mut second, &other));
            drop(first.take());
            assert!(alone(&mut first, &name), "the name is free again");
        }
        #[test]
        fn a_failing_claim_does_not_stop_listening() {
            // A backslash after the namespace is not a valid name.
            let mut held = None;
            assert!(system::claim(r"Local\a\b").is_err());
            assert_eq!(ask(&mut held, r"Local\a\b", true), None);
            assert!(held.is_none());
        }
        /// Not a test of its own: the other process in the test below.
        #[test]
        fn holder_process() {
            let Ok(name) = std::env::var("V2OSC_TEST_CLAIM") else {
                return;
            };
            // The waiting parent's own look at the name can be in the way for an instant.
            let _claim = loop {
                if let Some(claim) = system::claim(&name).unwrap() {
                    break claim;
                }
                std::thread::sleep(Duration::from_millis(7));
            };
            std::thread::sleep(Duration::from_secs(60));
        }
        #[test]
        fn a_killed_holder_lets_go() {
            let name = unique("killed");
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "rivals::tests::windows::holder_process"])
                .env("V2OSC_TEST_CLAIM", &name)
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let until = |taken: bool| {
                let end = Instant::now() + Duration::from_secs(20);
                while system::claim(&name).unwrap().is_none() != taken {
                    if Instant::now() > end {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                true
            };
            let taken = until(true);
            child.kill().unwrap();
            child.wait().unwrap();
            assert!(taken);
            assert!(until(false));
        }
        #[test]
        fn the_path_of_a_process_is_read() {
            let own = std::env::current_exe().unwrap();
            let path = system::path(std::process::id()).unwrap();
            assert_eq!(path.to_lowercase(), own.to_string_lossy().to_lowercase());
            assert_eq!(system::path(0), None);
        }
        #[test]
        fn recording_programs_are_listed_whatever_com_mode_the_thread_has() {
            use windows::Win32::System::Com::{
                COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
            };
            let me = std::process::id();
            // Twice, so an unbalanced start or stop on this thread would show.
            for _ in 0..2 {
                assert!(!system::recording().unwrap().contains(&me));
            }
            std::thread::spawn(move || {
                // SAFETY: balanced below, on the same thread.
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap() };
                assert!(!system::recording().unwrap().contains(&me));
                // SAFETY: as above.
                unsafe { CoUninitialize() };
            })
            .join()
            .unwrap();
        }
        #[test]
        fn the_owner_of_a_udp_port_is_named() {
            let socket = std::net::UdpSocket::bind(("127.0.0.1", 0)).unwrap();
            let port = socket.local_addr().unwrap().port();
            let own = std::env::current_exe().unwrap();
            let name = own.file_name().unwrap().to_string_lossy();
            assert_eq!(udp_owner(port).as_deref(), Some(&*name));
        }
    }
}
