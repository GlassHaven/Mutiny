//! Operating-system primitives isolated from the rest of the crate.
//!
//! Keeps OS-specific syscalls (`SO_PEERCRED` vs `LOCAL_PEERCRED`, `/proc` vs
//! `proc_pidinfo` vs `sysctl` vs `GetProcessTimes`, `getrandom` vs
//! `arc4random_buf` vs `BCryptGenRandom`, child pipe non-blocking IO, and
//! Windows owner-only DACL / TCP peer PID lookup) in one place so `ipc`,
//! `crypto`, `peers`, `mux`, `engine`, and `app` stay portable.

use std::io::{self, Read};
#[cfg(windows)]
use std::path::Path;

/// Initializes GTK for unit/integration tests when supported on the calling
/// thread. On macOS, AppKit/GTK4 aborts if `gtk4::init()` is called from a
/// `libtest` worker thread (`pthread_main_np() == 0`), so this returns `false`
/// there rather than panicking.
pub fn init_gtk_for_test() -> bool {
    #[cfg(target_os = "macos")]
    {
        if unsafe { libc::pthread_main_np() } == 0 {
            return false;
        }
    }
    gtk4::init().is_ok()
}

/// Kernel-verified peer credential on a local IPC connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerCred {
    pub pid: i32,
    pub uid: u32,
    pub gid: u32,
}

/// Resolves the user's home directory (`HOME`, falling back to `USERPROFILE` on
/// Windows when `HOME` is unset).
pub fn user_home_dir() -> Option<String> {
    if let Ok(h) = std::env::var("HOME")
        && !h.is_empty()
    {
        return Some(h);
    }
    #[cfg(windows)]
    if let Ok(up) = std::env::var("USERPROFILE")
        && !up.is_empty()
    {
        return Some(up);
    }
    #[cfg(windows)]
    if let (Ok(drive), Ok(path)) = (std::env::var("HOMEDRIVE"), std::env::var("HOMEPATH"))
        && !drive.is_empty()
        && !path.is_empty()
    {
        return Some(format!("{drive}{path}"));
    }
    None
}

/// Fills `buf` from the operating system's cryptographic random number
/// generator.
pub fn fill_random(buf: &mut [u8]) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let mut filled = 0usize;
        while filled < buf.len() {
            let rc = unsafe {
                libc::getrandom(
                    buf[filled..].as_mut_ptr() as *mut libc::c_void,
                    buf.len() - filled,
                    0,
                )
            };
            if rc < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
            filled += rc as usize;
        }
        Ok(())
    }

    #[cfg(any(
        target_os = "macos",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    {
        if !buf.is_empty() {
            unsafe {
                libc::arc4random_buf(buf.as_mut_ptr() as *mut libc::c_void, buf.len());
            }
        }
        Ok(())
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::Security::Cryptography::{
            BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
        };
        if buf.is_empty() {
            return Ok(());
        }
        for chunk in buf.chunks_mut(u32::MAX as usize) {
            let status = unsafe {
                BCryptGenRandom(
                    std::ptr::null_mut(),
                    chunk.as_mut_ptr(),
                    chunk.len() as u32,
                    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                )
            };
            if status != 0 {
                return Err(io::Error::other(format!(
                    "BCryptGenRandom failed with NTSTATUS 0x{status:08x}"
                )));
            }
        }
        Ok(())
    }
}

/// Current process effective user identifier (`0` on Windows, where carrier
/// isolation is enforced by per-user ACL-protected loopback cookies).
pub fn server_uid() -> u32 {
    #[cfg(unix)]
    {
        unsafe { libc::getuid() }
    }
    #[cfg(windows)]
    {
        0
    }
}

/// Reads the local machine hostname without spawning a child process.
pub fn local_hostname() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        let rc = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
        if rc != 0 {
            return String::from("localhost");
        }
        let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
        let name = String::from_utf8_lossy(&buf[..end]).into_owned();
        if name.is_empty() {
            String::from("localhost")
        } else {
            name
        }
    }
    #[cfg(windows)]
    {
        std::env::var("COMPUTERNAME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| String::from("localhost"))
    }
}

/// Marks a child stdout/stderr pipe non-blocking on POSIX (`O_NONBLOCK`). On
/// Windows, `drain_child_pipe_bounded` uses `PeekNamedPipe` prior to reading.
#[cfg(unix)]
pub fn set_child_pipe_nonblocking<T: std::os::fd::AsRawFd>(pipe: &T) {
    let fd = pipe.as_raw_fd();
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags >= 0 {
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
}

#[cfg(windows)]
pub fn set_child_pipe_nonblocking<T>(_pipe: &T) {}

/// Drains up to `budget` bytes from a child pipe without blocking the 4 ms GTK
/// main-loop tick. Bytes beyond `max_keep` are read and discarded so a chatty
/// child never fills the OS pipe buffer and stalls `try_wait`.
#[cfg(unix)]
pub fn drain_child_pipe_bounded<R: Read>(
    reader: &mut R,
    sink: &mut Vec<u8>,
    budget: &mut usize,
    max_keep: usize,
) {
    let mut buf = [0u8; 8192];
    while *budget > 0 {
        let want = (*budget).min(buf.len());
        match reader.read(&mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => {
                *budget -= n;
                if sink.len() < max_keep {
                    let keep = (max_keep - sink.len()).min(n);
                    sink.extend_from_slice(&buf[..keep]);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

#[cfg(windows)]
pub fn drain_child_pipe_bounded<R: Read + std::os::windows::io::AsRawHandle>(
    reader: &mut R,
    sink: &mut Vec<u8>,
    budget: &mut usize,
    max_keep: usize,
) {
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    let handle = reader.as_raw_handle();
    let mut buf = [0u8; 8192];
    while *budget > 0 {
        let mut avail: u32 = 0;
        let ok = unsafe {
            PeekNamedPipe(
                handle,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut avail,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || avail == 0 {
            break;
        }
        let want = (*budget).min(buf.len()).min(avail as usize);
        match reader.read(&mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => {
                *budget -= n;
                if sink.len() < max_keep {
                    let keep = (max_keep - sink.len()).min(n);
                    sink.extend_from_slice(&buf[..keep]);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

/// Reads kernel-verified peer credentials from an accepted Unix domain socket.
#[cfg(unix)]
pub fn unix_peer_credentials(stream: &std::os::unix::net::UnixStream) -> io::Result<PeerCred> {
    use std::os::fd::AsRawFd;
    let fd = stream.as_raw_fd();

    #[cfg(any(target_os = "linux", target_os = "openbsd"))]
    {
        let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        let rc = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                &mut cred as *mut libc::ucred as *mut libc::c_void,
                &mut len,
            )
        };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(PeerCred {
            pid: cred.pid,
            uid: cred.uid,
            gid: cred.gid,
        })
    }

    #[cfg(target_os = "macos")]
    {
        let mut cred: libc::xucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::xucred>() as libc::socklen_t;
        let rc = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_LOCAL,
                libc::LOCAL_PEERCRED,
                &mut cred as *mut libc::xucred as *mut libc::c_void,
                &mut len,
            )
        };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        if cred.cr_version != libc::XUCRED_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unexpected xucred version {}", cred.cr_version),
            ));
        }
        let mut pid: libc::pid_t = 0;
        let mut pid_len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
        let _ = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_LOCAL,
                libc::LOCAL_PEERPID,
                &mut pid as *mut libc::pid_t as *mut libc::c_void,
                &mut pid_len,
            )
        };
        let gid = if cred.cr_ngroups > 0 {
            cred.cr_groups[0]
        } else {
            0
        };
        Ok(PeerCred {
            pid,
            uid: cred.cr_uid,
            gid,
        })
    }

    #[cfg(any(target_os = "freebsd", target_os = "dragonfly"))]
    {
        let mut cred: libc::xucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::xucred>() as libc::socklen_t;
        let rc = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_LOCAL,
                libc::LOCAL_PEERCRED,
                &mut cred as *mut libc::xucred as *mut libc::c_void,
                &mut len,
            )
        };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        if cred.cr_version != libc::XUCRED_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unexpected xucred version {}", cred.cr_version),
            ));
        }
        #[cfg(target_os = "freebsd")]
        let pid = unsafe { cred.cr_pid__c_anonymous_union.cr_pid };
        #[cfg(not(target_os = "freebsd"))]
        let pid = 0;
        let gid = if cred.cr_ngroups > 0 {
            cred.cr_groups[0]
        } else {
            0
        };
        Ok(PeerCred {
            pid,
            uid: cred.cr_uid,
            gid,
        })
    }

    #[cfg(target_os = "netbsd")]
    {
        let mut cred: libc::unpcbid = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::unpcbid>() as libc::socklen_t;
        let rc = unsafe {
            libc::getsockopt(
                fd,
                0,
                libc::LOCAL_PEEREID,
                &mut cred as *mut libc::unpcbid as *mut libc::c_void,
                &mut len,
            )
        };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(PeerCred {
            pid: cred.unp_pid,
            uid: cred.unp_euid,
            gid: cred.unp_egid,
        })
    }
}

/// Looks up the owning process ID of a local IPv4 loopback TCP client (`peer_port`
/// -> `server_port`) from the Windows kernel TCP table.
#[cfg(windows)]
pub fn windows_tcp_peer_pid(server_port: u16, peer_port: u16) -> i32 {
    use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
        TCP_TABLE_OWNER_PID_CONNECTIONS,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;

    let mut size: u32 = 0;
    let rc = unsafe {
        GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        )
    };
    if rc != ERROR_INSUFFICIENT_BUFFER || size == 0 {
        return 0;
    }
    let mut buf = vec![0u8; size as usize + 256];
    let mut cap = buf.len() as u32;
    let rc = unsafe {
        GetExtendedTcpTable(
            buf.as_mut_ptr() as *mut core::ffi::c_void,
            &mut cap,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        )
    };
    if rc != 0 || (cap as usize) < std::mem::size_of::<u32>() {
        return 0;
    }
    let table_ptr = buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID;
    let count = unsafe { (*table_ptr).dwNumEntries } as usize;
    let row_size = std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
    let rows_offset = std::mem::offset_of!(MIB_TCPTABLE_OWNER_PID, table);
    let max_rows = buf.len().saturating_sub(rows_offset) / row_size;
    let rows =
        unsafe { std::slice::from_raw_parts((*table_ptr).table.as_ptr(), count.min(max_rows)) };
    let loopback_be = u32::from_ne_bytes([127, 0, 0, 1]);
    for row in rows {
        if row.dwLocalAddr != loopback_be || row.dwRemoteAddr != loopback_be {
            continue;
        }
        let loc = u16::from_be(row.dwLocalPort as u16);
        let rem = u16::from_be(row.dwRemotePort as u16);
        if loc == peer_port && rem == server_port {
            return row.dwOwningPid as i32;
        }
    }
    0
}

/// Bounded child termination for ConPTY child handles on Windows (`PaneEngine::drop`).
#[cfg(windows)]
pub(crate) fn windows_terminate_process_bounded(handle: *mut core::ffi::c_void) {
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};
    if handle.is_null() {
        return;
    }
    let waited = unsafe { WaitForSingleObject(handle, 100) };
    if waited == WAIT_OBJECT_0 {
        return;
    }
    unsafe {
        let _ = TerminateProcess(handle, 1);
        let _ = WaitForSingleObject(handle, 50);
    }
}

/// Returns the current process owner's Windows SID string (e.g. `S-1-5-21-...`).
#[cfg(windows)]
pub fn windows_current_user_sid_string() -> io::Result<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = std::ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut needed: u32 = 0;
    let _ = unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut needed) };
    if needed == 0 {
        unsafe { CloseHandle(token) };
        return Err(io::Error::last_os_error());
    }
    let mut buf = vec![0u8; needed as usize];
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr() as *mut core::ffi::c_void,
            needed,
            &mut needed,
        )
    };
    unsafe { CloseHandle(token) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let token_user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
    let mut wide_ptr: *mut u16 = std::ptr::null_mut();
    if unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut wide_ptr) } == 0
        || wide_ptr.is_null()
    {
        return Err(io::Error::last_os_error());
    }
    let mut len = 0usize;
    unsafe {
        while *wide_ptr.add(len) != 0 {
            len += 1;
        }
    }
    let slice = unsafe { std::slice::from_raw_parts(wide_ptr, len) };
    let sid_str = String::from_utf16_lossy(slice);
    unsafe {
        LocalFree(wide_ptr as *mut core::ffi::c_void);
    }
    Ok(sid_str)
}

/// Applies an SDDL DACL to `path` on Windows (`SetNamedSecurityInfoW`). Used to
/// lock `peers.json` and runtime cookie files to `"D:P(A;;FA;;;<UserSID>)"`
/// (equivalent to Unix `0600`).
#[cfg(windows)]
pub fn windows_apply_sddl_dacl(path: &Path, sddl: &str) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{FALSE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT,
        SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    };

    let sddl_w: Vec<u16> = std::ffi::OsStr::new(sddl)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl_w.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            std::ptr::null_mut(),
        )
    } == 0
        || sd.is_null()
    {
        return Err(io::Error::last_os_error());
    }
    let mut present = FALSE;
    let mut defaulted = FALSE;
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let ok = unsafe { GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted) };
    if ok == 0 || present == FALSE {
        unsafe { LocalFree(sd) };
        return Err(io::Error::last_os_error());
    }
    let path_w: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let err = unsafe {
        SetNamedSecurityInfoW(
            path_w.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            dacl,
            std::ptr::null(),
        )
    };
    unsafe { LocalFree(sd) };
    if err != 0 {
        return Err(io::Error::from_raw_os_error(err as i32));
    }
    Ok(())
}

/// Restricts `path` strictly to the current Windows user (`D:P(A;;FA;;;<SID>)`).
#[cfg(windows)]
pub fn windows_restrict_file_to_current_user(path: &Path) -> io::Result<()> {
    let sid = windows_current_user_sid_string()?;
    let sddl = format!("D:P(A;;FA;;;{sid})");
    windows_apply_sddl_dacl(path, &sddl)
}

/// Verifies on Windows that `path`'s DACL does not grant access to World/Everyone
/// (`WD`), Builtin Users (`BU`), Authenticated Users (`AU`), or Anonymous (`AN`),
/// matching Unix's `mode & 0o077 == 0` guard on `peers.json`.
#[cfg(windows)]
pub fn windows_verify_owner_only_acl(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
        SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};

    let path_w: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    let err = unsafe {
        GetNamedSecurityInfoW(
            path_w.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sd,
        )
    };
    if err != 0 || sd.is_null() {
        return Err(format!(
            "{}: could not inspect Windows DACL (win32 error {err})",
            path.display()
        ));
    }
    let mut sddl_ptr: *mut u16 = std::ptr::null_mut();
    let ok = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut sddl_ptr,
            std::ptr::null_mut(),
        )
    };
    unsafe { LocalFree(sd) };
    if ok == 0 || sddl_ptr.is_null() {
        return Err(format!(
            "{}: could not serialize Windows DACL",
            path.display()
        ));
    }
    let mut len = 0usize;
    unsafe {
        while *sddl_ptr.add(len) != 0 {
            len += 1;
        }
    }
    let sddl = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(sddl_ptr, len) });
    unsafe { LocalFree(sddl_ptr as *mut core::ffi::c_void) };

    for broad in [";WD)", ";BU)", ";AU)", ";AN)"] {
        if sddl.contains(broad) {
            return Err(format!(
                "{}: refusing to load peer credentials from broad Windows DACL {sddl}; expected owner-only ACL (0600 equivalent)",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Monotonic/epoch start timestamp for `pid` so a recycled PID never inherits
/// a dead process's session grant. Returns `0` if the process already exited or
/// the platform cannot inspect it.
pub fn process_start_time(pid: i32) -> u64 {
    if pid <= 0 {
        return 0;
    }

    #[cfg(target_os = "linux")]
    {
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
            return 0;
        };
        let Some((_, rest)) = stat.rsplit_once(')') else {
            return 0;
        };
        rest.split_whitespace()
            .nth(19)
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    #[cfg(target_os = "macos")]
    {
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let rc = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                &mut info as *mut libc::proc_bsdinfo as *mut libc::c_void,
                size,
            )
        };
        if rc < size {
            return 0;
        }
        info.pbi_start_tvsec
            .wrapping_mul(1_000_000)
            .wrapping_add(info.pbi_start_tvusec)
    }

    #[cfg(target_os = "freebsd")]
    {
        let mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, pid];
        let mut kp: libc::kinfo_proc = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::kinfo_proc>();
        let rc = unsafe {
            libc::sysctl(
                mib.as_ptr(),
                mib.len() as libc::c_uint,
                &mut kp as *mut libc::kinfo_proc as *mut libc::c_void,
                &mut len,
                std::ptr::null(),
                0,
            )
        };
        if rc != 0 || len == 0 {
            return 0;
        }
        (kp.ki_start.tv_sec as u64)
            .wrapping_mul(1_000_000)
            .wrapping_add(kp.ki_start.tv_usec as u64)
    }

    #[cfg(not(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "freebsd",
        windows
    )))]
    {
        let _ = pid;
        0
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
        use windows_sys::Win32::System::Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32) };
        if handle.is_null() {
            return 0;
        }
        let mut creation = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut exit = creation;
        let mut kernel = creation;
        let mut user = creation;
        let ok =
            unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
        unsafe {
            CloseHandle(handle);
        }
        if ok == 0 {
            return 0;
        }
        ((creation.dwHighDateTime as u64) << 32) | (creation.dwLowDateTime as u64)
    }
}

/// Reads the command-line argv of the foreground process group on `pty_fd` so
/// Mutiny can detect interactive `tmux attach` or `zellij attach` inside a
/// plain shell pane.
#[cfg(unix)]
pub fn pty_foreground_argv(pty_fd: i32) -> Option<Vec<String>> {
    let pgrp = unsafe { libc::tcgetpgrp(pty_fd) };
    if pgrp <= 0 {
        return None;
    }

    #[cfg(target_os = "linux")]
    {
        let raw = std::fs::read(format!("/proc/{pgrp}/cmdline")).ok()?;
        Some(
            raw.split(|b| *b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect(),
        )
    }

    #[cfg(target_os = "macos")]
    {
        let mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pgrp];
        let mut len: libc::size_t = 0;
        if unsafe {
            libc::sysctl(
                mib.as_ptr() as *mut libc::c_int,
                3,
                std::ptr::null_mut(),
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        } != 0
            || len < std::mem::size_of::<libc::c_int>()
            || len > 262_144
        {
            return None;
        }
        let mut buf = vec![0u8; len];
        if unsafe {
            libc::sysctl(
                mib.as_ptr() as *mut libc::c_int,
                3,
                buf.as_mut_ptr() as *mut libc::c_void,
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        } != 0
            || len < 4
        {
            return None;
        }
        buf.truncate(len);
        let argc = i32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]);
        if argc <= 0 {
            return None;
        }
        let rest = &buf[4..];
        let exec_end = rest.iter().position(|&b| b == 0)?;
        let mut pos = exec_end;
        while pos < rest.len() && rest[pos] == 0 {
            pos += 1;
        }
        let mut out = Vec::new();
        for seg in rest[pos..].split(|&b| b == 0) {
            if out.len() >= argc as usize {
                break;
            }
            if !seg.is_empty() {
                out.push(String::from_utf8_lossy(seg).into_owned());
            }
        }
        (!out.is_empty()).then_some(out)
    }

    #[cfg(target_os = "freebsd")]
    {
        let mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ARGS, pgrp];
        let mut len: libc::size_t = 0;
        if unsafe {
            libc::sysctl(
                mib.as_ptr(),
                mib.len() as libc::c_uint,
                std::ptr::null_mut(),
                &mut len,
                std::ptr::null(),
                0,
            )
        } != 0
            || len == 0
            || len > 262_144
        {
            return None;
        }
        let mut buf = vec![0u8; len];
        if unsafe {
            libc::sysctl(
                mib.as_ptr(),
                mib.len() as libc::c_uint,
                buf.as_mut_ptr() as *mut libc::c_void,
                &mut len,
                std::ptr::null(),
                0,
            )
        } != 0
        {
            return None;
        }
        buf.truncate(len);
        let out: Vec<String> = buf
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        (!out.is_empty()).then_some(out)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "freebsd")))]
    {
        let _ = pgrp;
        None
    }
}

/// Resolves the slave TTY device path (e.g. `/dev/pts/2` on Linux or
/// `/dev/ttys003` on macOS) for a PTY master file descriptor without using
/// non-reentrant `ptsname`. Used to match open panes against `tmux list-clients`
/// `#{client_tty}` so externally renamed sessions update automatically.
#[cfg(unix)]
pub fn pty_slave_name(master_fd: i32) -> Option<String> {
    if master_fd < 0 {
        return None;
    }

    #[cfg(target_os = "linux")]
    {
        let mut pty_num: libc::c_uint = 0;
        let rc = unsafe { libc::ioctl(master_fd, libc::TIOCGPTN, &mut pty_num) };
        if rc == 0 {
            Some(format!("/dev/pts/{pty_num}"))
        } else {
            None
        }
    }

    #[cfg(target_os = "macos")]
    {
        let mut buf = [0u8; 128];
        let rc = unsafe {
            libc::ioctl(
                master_fd,
                libc::c_ulong::from(libc::TIOCPTYGNAME),
                buf.as_mut_ptr(),
            )
        };
        if rc == 0 {
            let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            let path = std::str::from_utf8(&buf[..nul]).ok()?;
            if path.starts_with('/') {
                return Some(path.to_owned());
            }
        }
        None
    }

    #[cfg(any(target_os = "freebsd", target_os = "netbsd"))]
    {
        let mut buf = [0u8; 128];
        let rc = unsafe {
            libc::ptsname_r(
                master_fd,
                buf.as_mut_ptr().cast::<libc::c_char>(),
                buf.len(),
            )
        };
        if rc == 0 {
            let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            let path = std::str::from_utf8(&buf[..nul]).ok()?;
            if path.starts_with('/') {
                return Some(path.to_owned());
            }
        }
        None
    }

    #[cfg(not(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "freebsd",
        target_os = "netbsd"
    )))]
    {
        let _ = master_fd;
        None
    }
}

#[cfg(not(unix))]
pub fn pty_slave_name(_master_fd: i32) -> Option<String> {
    None
}
