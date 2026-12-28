//! TCP ports the running VRChat process listens on, from the system's own tables. The output of
//! tasklist and netstat is translated on other Windows languages.

/// Loopback TCP ports that VRChat listens on, sorted, across every running copy.
pub fn vrchat() -> Vec<u16> {
    let pids: Vec<u32> = processes()
        .into_iter()
        .filter(|(_, name)| name.eq_ignore_ascii_case("VRChat.exe"))
        .map(|(pid, _)| pid)
        .collect();
    if pids.is_empty() {
        return vec![];
    }
    listening(&pids)
}

/// Every running process as its id and executable name, without the path.
#[cfg(windows)]
pub fn processes() -> Vec<(u32, String)> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    };
    let mut found = vec![];
    // SAFETY: the entry is plain data with its size set, and the snapshot is closed once, here.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let name = entry.szExeFile;
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            found.push((entry.th32ProcessID, String::from_utf16_lossy(&name[..end])));
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    found
}

/// The ports on which any of these processes accepts connections to 127.0.0.1.
#[cfg(windows)]
fn listening(pids: &[u32]) -> Vec<u16> {
    use windows_sys::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR},
        NetworkManagement::IpHelper::{GetExtendedTcpTable, TCP_TABLE_OWNER_PID_LISTENER},
        Networking::WinSock::AF_INET,
    };
    // u32 keeps the buffer aligned for the table, which is made of DWORDs only.
    let mut table: Vec<u32> = vec![];
    // The table can grow between the call that gives its size and the one that fills it.
    for _ in 0..8 {
        let mut size = (table.len() * size_of::<u32>()) as u32;
        // SAFETY: the buffer holds `size` writable bytes.
        let status = unsafe {
            GetExtendedTcpTable(
                table.as_mut_ptr().cast(),
                &mut size,
                0,
                AF_INET as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        match status {
            NO_ERROR => return owned(&table, pids),
            ERROR_INSUFFICIENT_BUFFER => {
                table.resize((size as usize).div_ceil(size_of::<u32>()) + 16 * ROW, 0)
            }
            _ => break,
        }
    }
    vec![]
}

/// DWORDs in a MIB_TCPROW_OWNER_PID: state, local address and port, remote address and port, owner.
#[cfg(any(windows, test))]
const ROW: usize = 6;

/// Reads a MIB_TCPTABLE_OWNER_PID, a row count followed by the rows.
#[cfg(any(windows, test))]
fn owned(table: &[u32], pids: &[u32]) -> Vec<u16> {
    use std::net::Ipv4Addr;
    let Some((&count, rows)) = table.split_first() else {
        return vec![];
    };
    let mut ports: Vec<u16> = rows
        .as_chunks::<ROW>()
        .0
        .iter()
        .take(count as usize)
        .filter(|row| {
            let address = Ipv4Addr::from(row[1].to_ne_bytes());
            pids.contains(&row[5])
                && (address == Ipv4Addr::LOCALHOST || address == Ipv4Addr::UNSPECIFIED)
        })
        // The port is in network order in the low half; the high half may hold anything.
        .map(|row| u16::from_be(row[2] as u16))
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

#[cfg(not(windows))]
pub fn processes() -> Vec<(u32, String)> {
    vec![]
}
#[cfg(not(windows))]
fn listening(_: &[u32]) -> Vec<u16> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_listener_is_found_only_for_its_own_process_and_only_while_open() {
        let me = std::process::id();
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(listening(&[me]).contains(&port));
        assert!(listening(&[0, me]).contains(&port));
        let others: Vec<u32> = processes()
            .into_iter()
            .map(|(pid, _)| pid)
            .filter(|&pid| pid != me)
            .collect();
        assert!(!listening(&others).contains(&port));
        drop(listener);
        assert!(!listening(&[me]).contains(&port));
    }

    #[cfg(windows)]
    #[test]
    fn this_program_is_among_the_processes() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_str().unwrap();
        assert!(
            processes()
                .iter()
                .any(|(pid, n)| *pid == std::process::id() && n.eq_ignore_ascii_case(name))
        );
    }

    #[test]
    fn table_rows_are_filtered_and_ports_are_in_host_order() {
        let row = |ip: [u8; 4], port: u16, pid| {
            let high_half = 0xABCD_0000;
            [
                2,
                u32::from_ne_bytes(ip),
                port.to_be() as u32 | high_half,
                0,
                0,
                pid,
            ]
        };
        let rows = [
            row([127, 0, 0, 1], 9001, 7),
            row([0, 0, 0, 0], 80, 8),
            row([0, 0, 0, 0], 9001, 8),
            row([192, 168, 1, 5], 81, 7),
            row([127, 0, 0, 1], 82, 9),
            // Past the count: left over from a larger read.
            row([127, 0, 0, 1], 83, 7),
        ];
        let mut table = vec![5];
        table.extend(rows.concat());
        assert_eq!(owned(&table, &[7, 8]), [80, 9001]);
        assert!(owned(&[], &[7]).is_empty());
    }
}
