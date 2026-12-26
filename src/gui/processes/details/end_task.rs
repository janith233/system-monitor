// Keep a handle to the process selected in the UI. Never terminate by PID alone.
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::Path;

type Check<T> = Result<T, String>;
const QUERY: u32 = 0x1000;
const TERMINATE: u32 = 1;
const SYNCHRONIZE: u32 = 0x0010_0000;
const WAIT_TIMEOUT: u32 = 258;
const TOKEN_QUERY: u32 = 8;
const TOKEN_USER: u32 = 1;
const TOKEN_SESSION: u32 = 12;
const TOKEN_ELEVATION: u32 = 20;
const CHANGED: &str = "Process identity changed. Return to the list and select again.";
const DENIED: &str = "Windows denied access or the process has exited.";

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FileTime {
    low: u32,
    high: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> RawHandle;
    fn GetCurrentProcess() -> RawHandle;
    fn GetProcessTimes(h: RawHandle, start: *mut FileTime, exit: *mut FileTime,
                       kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn IsProcessCritical(h: RawHandle, critical: *mut i32) -> i32;
    fn WaitForSingleObject(h: RawHandle, ms: u32) -> u32;
    fn QueryFullProcessImageNameW(h: RawHandle, flags: u32, buffer: *mut u16, len: *mut u32) -> i32;
    fn GetWindowsDirectoryW(buffer: *mut u16, len: u32) -> u32;
    fn TerminateProcess(h: RawHandle, code: u32) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: RawHandle, access: u32, token: *mut RawHandle) -> i32;
    fn GetTokenInformation(token: RawHandle, class: u32, data: RawHandle,
                           size: u32, written: *mut u32) -> i32;
    fn EqualSid(left: RawHandle, right: RawHandle) -> i32;
}

fn own(raw: RawHandle) -> Check<OwnedHandle> {
    if raw.is_null() {
        return Err(DENIED.into());
    }
    // Only called for new, non-null process or token handles from Windows.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

fn token(process: RawHandle) -> Check<OwnedHandle> {
    let mut result = std::ptr::null_mut();
    // The caller keeps the process handle live. The output slot is writable.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut result) } == 0 {
        return Err(DENIED.into());
    }
    own(result)
}

fn scalar(token: &OwnedHandle, class: u32, label: &str) -> Check<u32> {
    // Both TokenSessionId and TOKEN_ELEVATION use a single DWORD, even on x64.
    let mut field = u32::MAX;
    let mut written = 0u32;
    let size = std::mem::size_of::<u32>() as u32;
    // SAFETY: the output is exactly one writable DWORD and the handle stays live.
    let ok = unsafe {
        GetTokenInformation(token.as_raw_handle(), class, std::ptr::from_mut(&mut field).cast(),
                            size, &mut written)
    };
    if ok == 0 {
        return Err(format!("{label} query failed. {}", std::io::Error::last_os_error()));
    }
    if written != size || field == u32::MAX {
        return Err(format!("{label} returned an invalid DWORD ({written} bytes)."));
    }
    Ok(field)
}

fn user_info(token: &OwnedHandle, label: &str) -> Check<Vec<usize>> {
    let mut needed = 0u32;
    // SAFETY: a null, zero-length probe asks Windows for the size of TOKEN_USER.
    let probe = unsafe {
        GetTokenInformation(token.as_raw_handle(), TOKEN_USER, std::ptr::null_mut(), 0, &mut needed)
    };
    let error = std::io::Error::last_os_error();
    if probe != 0 || error.raw_os_error() != Some(122) || !(12..=65536).contains(&needed) {
        return Err(format!("{label} size query failed ({needed} bytes). {error}"));
    }
    let mut data = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
    let mut written = 0u32;
    // SAFETY: pointer-aligned storage holds at least the requested number of bytes.
    let ok = unsafe {
        GetTokenInformation(token.as_raw_handle(), TOKEN_USER, data.as_mut_ptr().cast(),
                            needed, &mut written)
    };
    if ok == 0 {
        return Err(format!("{label} query failed. {}", std::io::Error::last_os_error()));
    }
    let offset = data[0].wrapping_sub(data.as_ptr() as usize);
    if written > needed || offset < std::mem::size_of::<usize>()
        || offset.saturating_add(8) > written as usize {
        return Err(format!("{label} returned invalid SID data ({written} bytes)."));
    }
    Ok(data)
}

fn check_owner(h: RawHandle) -> Check<()> {
    // GetCurrentProcess returns a borrowed pseudo-handle. Never close it.
    let me = token(unsafe { GetCurrentProcess() })?;
    let other = token(h)?;
    let session = scalar(&other, TOKEN_SESSION, "Target session")?;
    if session == 0 || session != scalar(&me, TOKEN_SESSION, "Monitor session")? {
        return Err("Services and other Windows sessions are protected.".into());
    }
    if scalar(&other, TOKEN_ELEVATION, "Target elevation")? != 0 {
        return Err("Elevated processes are protected.".into());
    }
    let a = user_info(&me, "Monitor user")?;
    let b = user_info(&other, "Target user")?;
    // TOKEN_USER begins with a SID pointer into its buffer. Keep both buffers live.
    if unsafe { EqualSid(a[0] as RawHandle, b[0] as RawHandle) } == 0 {
        return Err("Only your own processes can be ended.".into());
    }
    Ok(())
}

fn created(h: RawHandle) -> Check<u64> {
    let [mut start, mut end, mut kernel, mut user] = [FileTime::default(); 4];
    // The four FILETIME outputs are independent and writable.
    if unsafe { GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user) } == 0 {
        return Err(DENIED.into());
    }
    Ok((u64::from(start.high) << 32) | u64::from(start.low))
}

fn path_allowed(path: &str, windows: &str) -> bool {
    let lower = path.to_lowercase();
    let root = windows.trim_end_matches('\\').to_lowercase();
    let bytes = lower.as_bytes();
    !root.is_empty() && bytes.len() > 3 && bytes[0].is_ascii_alphabetic()
        && &bytes[1..3] == b":\\" && !lower.starts_with(&format!("{root}\\"))
        && !lower.contains("\\windows\\") && !lower.contains("\\..\\")
        && !lower.contains(char::REPLACEMENT_CHARACTER) && lower.ends_with(".exe")
}

fn image(h: RawHandle) -> Check<String> {
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    // Each API receives the buffer capacity in UTF-16 code units.
    if unsafe { QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) } == 0 {
        return Err(DENIED.into());
    }
    let path = String::from_utf16(&buf[..len as usize]).map_err(|_| CHANGED)?;
    let n = unsafe { GetWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return Err("Cannot verify Windows directory.".into());
    }
    let windows = String::from_utf16(&buf[..n]).map_err(|_| CHANGED)?;
    if !path_allowed(&path, &windows) {
        return Err("Windows components and unverified paths are protected.".into());
    }
    Ok(path)
}

fn eligible(pid: u32, start: u64, name: &str) -> bool {
    pid > 4 && pid != std::process::id() && start > 0
        && !["system-monitor.exe", "explorer.exe", "winlogon.exe", "csrss.exe",
             "lsass.exe", "services.exe", "smss.exe", "svchost.exe", "wininit.exe",
             "dwm.exe", "taskmgr.exe", "registry", "system"]
            .iter().any(|n| name.eq_ignore_ascii_case(n))
}

fn inspect(h: RawHandle) -> Check<(u64, String)> {
    let mut critical = 1;
    // Zero timeout keeps this check non-blocking. Unknown status is unsafe.
    if unsafe { WaitForSingleObject(h, 0) } != WAIT_TIMEOUT {
        return Err(CHANGED.into());
    }
    if unsafe { IsProcessCritical(h, &mut critical) } == 0 || critical != 0 {
        return Err("Critical process or critical status unavailable.".into());
    }
    check_owner(h)?;
    Ok((created(h)?, image(h)?))
}

pub(super) struct Target {
    handle: OwnedHandle,
    pid: u32,
    identity: (u64, String),
}

impl Target {
    pub(super) fn capture(pid: u32, start: u64, name: &str, path: Option<&str>) -> Check<Self> {
        if !eligible(pid, start, name) {
            return Err("Protected process or unavailable start time.".into());
        }
        let path = path.ok_or("Executable path unavailable.")?;
        // Keep only query and synchronization rights while viewing the details.
        let handle = own(unsafe { OpenProcess(QUERY | SYNCHRONIZE, 0, pid) })?;
        let identity = inspect(handle.as_raw_handle())?;
        let seconds = (identity.0 / 10_000_000).checked_sub(11_644_473_600);
        if seconds != Some(start) || !identity.1.eq_ignore_ascii_case(path)
            || !Path::new(path).file_name().and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            return Err(CHANGED.into());
        }
        Ok(Self { handle, pid, identity })
    }

    pub(super) fn end(&self) -> Check<()> {
        // Request termination rights only after confirmation. Verify the exact
        // creation tick, path and security policy on the handle used to end it.
        let handle = own(unsafe { OpenProcess(QUERY | SYNCHRONIZE | TERMINATE, 0, self.pid) })?;
        let h = handle.as_raw_handle();
        if inspect(h)? != self.identity
            || unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) } != WAIT_TIMEOUT {
            return Err(CHANGED.into());
        }
        // No further PID lookup. Windows completes termination asynchronously.
        if unsafe { TerminateProcess(h, 1) } == 0 {
            return Err(DENIED.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_self_and_reserved_pids() {
        for pid in [0, 4, std::process::id()] {
            assert!(!eligible(pid, 1, "example.exe"));
        }
    }

    #[test]
    fn rejects_unknown_creation_time() {
        assert!(!eligible(900, 0, "test.exe"));
    }

    #[test]
    fn protects_shell_and_monitor_names() {
        for name in ["EXPLORER.EXE", "System-Monitor.exe", "csrss.exe"] {
            assert!(!eligible(900, 1, name));
        }
    }

    #[test]
    fn rejects_windows_and_unverified_paths() {
        for path in [r"C:\WINDOWS\System32\cmd.exe", r"D:\WinNT\test.exe",
                     r"C:\Programs\..\Windows\app.exe", r"\\server\app.exe", "test.exe"] {
            assert!(!path_allowed(path, r"D:\WinNT"));
        }
        assert!(path_allowed(r"C:\Programs\app.exe", r"C:\Windows"));
    }

    #[test]
    fn windows_reports_creation_time_for_current_process() {
        // Read-only. Never request termination rights in tests.
        let ticks = created(unsafe { GetCurrentProcess() }).expect("GetProcessTimes");
        assert!(ticks > 116_444_736_000_000_000);
    }

    #[test]
    fn reads_current_windows_token() {
        let me = token(unsafe { GetCurrentProcess() }).expect("Open current process token");
        let session = scalar(&me, TOKEN_SESSION, "Current session").expect("TokenSessionId");
        let elevation = scalar(&me, TOKEN_ELEVATION, "Current elevation").expect("TokenElevation");
        let a = user_info(&me, "First user").expect("TokenUser");
        let b = user_info(&me, "Second user").expect("TokenUser");
        assert_ne!(unsafe { EqualSid(a[0] as RawHandle, b[0] as RawHandle) }, 0);
        println!("Token verified. Session {session}, elevation {elevation}");
    }
}
