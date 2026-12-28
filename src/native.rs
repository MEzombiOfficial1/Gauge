use std::{
    collections::HashMap,
    io,
    mem::size_of,
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{Diagnostics::ToolHelp::*, RemoteDesktop::*, Services::*, Threading::*},
    UI::{Shell::*, WindowsAndMessaging::*},
};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe {
        let mut n = 0;
        while *ptr.add(n) != 0 {
            n += 1
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, n))
    }
}
fn ok(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                CloseHandle(self.0);
            }
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Key {
    pub pid: u32,
    pub born: u64,
}
#[derive(Clone, Copy, Default)]
pub struct Info {
    pub key: Key,
    pub priority: u32,
    pub handles: u32,
    pub affinity: usize,
    pub available: usize,
    pub eco: bool,
    pub critical: bool,
}
fn born(h: HANDLE) -> u64 {
    unsafe {
        let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
        if GetProcessTimes(h, &mut created, &mut exit, &mut kernel, &mut user) == 0 {
            return 0;
        }
        (created.dwHighDateTime as u64) << 32 | created.dwLowDateTime as u64
    }
}
pub fn info(pid: u32) -> Info {
    unsafe {
        let mut result = Info {
            key: Key { pid, born: 0 },
            critical: true,
            ..Default::default()
        };
        let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid));
        if h.0.is_null() {
            return result;
        }
        result.key.born = born(h.0);
        result.priority = GetPriorityClass(h.0);
        GetProcessHandleCount(h.0, &mut result.handles);
        GetProcessAffinityMask(h.0, &mut result.affinity, &mut result.available);
        let mut critical = 1;
        result.critical = IsProcessCritical(h.0, &mut critical) == 0 || critical != 0;
        let mut power = PROCESS_POWER_THROTTLING_STATE {
            Version: 1,
            ControlMask: 0,
            StateMask: 0,
        };
        result.eco = GetProcessInformation(
            h.0,
            ProcessPowerThrottling,
            (&mut power as *mut PROCESS_POWER_THROTTLING_STATE).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        ) != 0
            && power.StateMask & 1 != 0;
        result
    }
}
pub const PRIORITIES: [(&str, u32); 6] = [
    ("Low", IDLE_PRIORITY_CLASS),
    ("Below normal", BELOW_NORMAL_PRIORITY_CLASS),
    ("Normal", NORMAL_PRIORITY_CLASS),
    ("Above normal", ABOVE_NORMAL_PRIORITY_CLASS),
    ("High", HIGH_PRIORITY_CLASS),
    ("Realtime", REALTIME_PRIORITY_CLASS),
];
#[derive(Clone, Copy)]
pub enum Change {
    End,
    Priority(u32),
    Efficiency(bool),
    Affinity(usize),
}
pub fn modify(key: Key, what: Change) -> io::Result<()> {
    if key.pid <= 4 || key.pid == std::process::id() || key.born == 0 {
        return Err(io::Error::other("Protected process"));
    }
    unsafe {
        let h = Handle(OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION
                | if matches!(what, Change::End) {
                    PROCESS_TERMINATE
                } else {
                    PROCESS_SET_INFORMATION
                },
            0,
            key.pid,
        ));
        if h.0.is_null() {
            return Err(io::Error::last_os_error());
        }
        if born(h.0) != key.born {
            return Err(io::Error::other("This process has exited."));
        }
        let mut critical = 1;
        ok(IsProcessCritical(h.0, &mut critical))?;
        if critical != 0 {
            return Err(io::Error::other("Windows marks this process as critical."));
        }
        match what {
            Change::End => ok(TerminateProcess(h.0, 1)),
            Change::Priority(n) => ok(SetPriorityClass(h.0, n)),
            Change::Affinity(mask) => ok(SetProcessAffinityMask(h.0, mask)),
            Change::Efficiency(on) => {
                let state = PROCESS_POWER_THROTTLING_STATE {
                    Version: 1,
                    ControlMask: u32::from(on),
                    StateMask: u32::from(on),
                };
                ok(SetProcessInformation(
                    h.0,
                    ProcessPowerThrottling,
                    (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
                    size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
                ))?;
                ok(SetPriorityClass(
                    h.0,
                    if on {
                        IDLE_PRIORITY_CLASS
                    } else {
                        NORMAL_PRIORITY_CLASS
                    },
                ))
            }
        }
    }
}
pub fn thread_counts() -> HashMap<u32, u32> {
    unsafe {
        let mut map = HashMap::new();
        let snap = Handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0));
        if snap.0 == INVALID_HANDLE_VALUE {
            return map;
        }
        let mut proc = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap.0, &mut proc);
        while more != 0 {
            map.insert(proc.th32ProcessID, proc.cntThreads);
            more = Process32NextW(snap.0, &mut proc);
        }
        map
    }
}
#[derive(Default, Clone)]
pub struct Window {
    pub handle: usize,
    pub title: String,
    pub hung: bool,
}
pub fn windows() -> HashMap<u32, Window> {
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
        unsafe {
            if IsWindowVisible(hwnd) == 0
                || !GetWindow(hwnd, GW_OWNER).is_null()
                || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
            {
                return 1;
            }
            let mut buf = [0u16; 300];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), 300);
            if len > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                let map = &mut *(data as *mut HashMap<u32, Window>);
                map.entry(pid).or_insert_with(|| Window {
                    title: String::from_utf16_lossy(&buf[..len as usize]),
                    handle: hwnd as usize,
                    hung: IsHungAppWindow(hwnd) != 0,
                });
            }
            1
        }
    }
    let mut map = HashMap::new();
    unsafe {
        EnumWindows(
            Some(visit),
            (&mut map as *mut HashMap<u32, Window>) as isize,
        );
    }
    map
}
pub fn focus(win: &Window, pid: u32) {
    unsafe {
        let h = win.handle as HWND;
        let mut owner = 0;
        GetWindowThreadProcessId(h, &mut owner);
        if owner == pid {
            if IsIconic(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
        }
    }
}
pub fn launch(path: &str, args: &str, admin: bool) -> io::Result<()> {
    let verb = wide(if admin { "runas" } else { "open" });
    let rc = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            wide(path).as_ptr(),
            wide(args).as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if rc <= 32 {
        Err(io::Error::other(format!(
            "Windows could not open {path} (code {rc})."
        )))
    } else {
        Ok(())
    }
}
pub fn properties(path: &str) -> io::Result<()> {
    unsafe {
        ok(SHObjectProperties(
            null_mut(),
            SHOP_FILEPATH as u32,
            wide(path).as_ptr(),
            null(),
        ))
    }
}
pub fn icon(path: &str) -> Option<Vec<u8>> {
    unsafe {
        if path.is_empty() || path.starts_with(r"\\") {
            return None;
        }
        let mut data = SHFILEINFOW::default();
        if SHGetFileInfoW(
            wide(path).as_ptr(),
            0,
            &mut data,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        ) == 0
        {
            return None;
        }
        let dc = CreateCompatibleDC(null_mut());
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let image = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut result = None;
        if !image.is_null() && !bits.is_null() {
            let old = SelectObject(dc, image);
            if DrawIconEx(dc, 0, 0, data.hIcon, 32, 32, 0, null_mut(), DI_NORMAL) != 0 {
                GdiFlush();
                let mut bytes = std::slice::from_raw_parts(bits as *const u8, 4096).to_vec();
                let pixels = bytes.as_chunks_mut::<4>().0;
                for p in pixels.iter_mut() {
                    p.swap(0, 2)
                }
                if pixels.iter().any(|p| p[3] != 0) {
                    result = Some(bytes)
                }
            }
            SelectObject(dc, old);
            DeleteObject(image);
        }
        DeleteDC(dc);
        DestroyIcon(data.hIcon);
        result
    }
}
#[derive(Clone, Debug)]
pub struct Session {
    pub id: u32,
    pub name: String,
    pub state: &'static str,
}
pub fn sessions() -> Vec<Session> {
    unsafe {
        let mut data = null_mut();
        let mut count = 0;
        let mut out = Vec::new();
        if WTSEnumerateSessionsW(null_mut(), 0, 1, &mut data, &mut count) != 0 {
            for i in 0..count {
                let session = &*data.add(i as usize);
                let mut name = null_mut();
                let mut len = 0;
                if WTSQuerySessionInformationW(
                    null_mut(),
                    session.SessionId,
                    WTSUserName,
                    &mut name,
                    &mut len,
                ) != 0
                {
                    let user = string(name);
                    WTSFreeMemory(name.cast());
                    if !user.is_empty() {
                        out.push(Session {
                            id: session.SessionId,
                            name: user,
                            state: match session.State {
                                0 => "Active",
                                4 => "Disconnected",
                                _ => "Connected",
                            },
                        })
                    }
                }
            }
            WTSFreeMemory(data.cast())
        }
        out
    }
}
pub fn session_action(id: u32, name: &str, logout: bool) -> io::Result<()> {
    if !sessions().iter().any(|s| s.id == id && s.name == name) {
        return Err(io::Error::other("Session has changed."));
    }
    unsafe {
        ok(if logout {
            WTSLogoffSession(null_mut(), id, 0)
        } else {
            WTSDisconnectSession(null_mut(), id, 0)
        })
    }
}
#[derive(Clone)]
pub struct Service {
    pub name: String,
    pub display: String,
    pub status: &'static str,
    pub pid: u32,
}
struct Sc(SC_HANDLE);
impl Drop for Sc {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}
fn scm(rights: u32) -> io::Result<Sc> {
    unsafe {
        let handle = OpenSCManagerW(null(), null(), rights);
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Sc(handle))
        }
    }
}
pub fn services() -> io::Result<Vec<Service>> {
    unsafe {
        let manager = scm(SC_MANAGER_ENUMERATE_SERVICE)?;
        let mut buffer = vec![0usize; 262144 / size_of::<usize>()];
        let (mut resume, mut needed, mut count) = (0, 0, 0);
        let mut out = Vec::new();
        loop {
            let rc = EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                buffer.as_mut_ptr().cast(),
                262144,
                &mut needed,
                &mut count,
                &mut resume,
                null(),
            );
            if rc == 0 && GetLastError() != ERROR_MORE_DATA {
                return Err(io::Error::last_os_error());
            }
            for v in std::slice::from_raw_parts(
                buffer.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
                count as usize,
            ) {
                let s = v.ServiceStatusProcess;
                out.push(Service {
                    name: string(v.lpServiceName),
                    display: string(v.lpDisplayName),
                    pid: s.dwProcessId,
                    status: match s.dwCurrentState {
                        SERVICE_RUNNING => "Running",
                        SERVICE_STOPPED => "Stopped",
                        SERVICE_PAUSED => "Paused",
                        2 => "Starting",
                        3 => "Stopping",
                        _ => "Pending",
                    },
                })
            }
            if rc != 0 {
                break;
            }
        }
        Ok(out)
    }
}
pub fn service_action(name: &str, action: &str) -> io::Result<()> {
    unsafe {
        let manager = scm(SC_MANAGER_CONNECT)?;
        let rights = match action {
            "Start" => SERVICE_START,
            "Stop" => SERVICE_STOP,
            _ => SERVICE_STOP | SERVICE_START | SERVICE_QUERY_STATUS,
        };
        let h = Sc(OpenServiceW(manager.0, wide(name).as_ptr(), rights));
        if h.0.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut status = SERVICE_STATUS::default();
        if action != "Start" {
            ok(ControlService(h.0, SERVICE_CONTROL_STOP, &mut status))?;
        }
        if action == "Restart" {
            for _ in 0..100 {
                ok(QueryServiceStatus(h.0, &mut status))?;
                if status.dwCurrentState == SERVICE_STOPPED {
                    break;
                }
                std::thread::sleep(Duration::from_millis(150))
            }
        }
        if action != "Stop" {
            ok(StartServiceW(h.0, 0, null()))?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifecycle() {
        let mut child = std::process::Command::new("ping.exe")
            .args(["-n", "15", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let id = info(child.id()).key;
        assert_ne!(id.born, 0);
        assert!(
            modify(
                Key {
                    born: id.born + 1,
                    ..id
                },
                Change::End
            )
            .is_err()
        );
        modify(id, Change::Priority(BELOW_NORMAL_PRIORITY_CLASS)).unwrap();
        assert_eq!(info(id.pid).priority, BELOW_NORMAL_PRIORITY_CLASS);
        modify(id, Change::End).unwrap();
        child.wait().unwrap();
    }
    #[test]
    fn enumeration() {
        assert!(!services().unwrap().is_empty());
        assert!(thread_counts().contains_key(&std::process::id()));
    }
}
