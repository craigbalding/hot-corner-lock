use crate::core::{Corner, Detector, Rect, activation_area};
use std::cell::Cell;
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
    System::{
        LibraryLoader::GetModuleHandleW,
        RemoteDesktop::*,
        Shutdown::LockWorkStation,
        Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken},
    },
    UI::{HiDpi::*, WindowsAndMessaging::*},
};
use windows_sys::core::BOOL;

const POLL_MS: u32 = 50;
const REFRESH: Duration = Duration::from_secs(2);

struct Config {
    corner: Corner,
    display: Option<Vec<u16>>,
    dwell: Duration,
    pixels: i32,
}

fn parse() -> Result<Option<Config>, String> {
    let mut args = std::env::args_os().skip(1);
    let mut config = Config {
        corner: Corner::TopRight,
        display: None,
        dwell: Duration::from_millis(500),
        pixels: 3,
    };
    while let Some(flag) = args.next() {
        let flag = flag.to_str().ok_or("invalid argument encoding")?;
        if flag == "--help" {
            println!(
                "hot-corner-lock [--corner top-left|top-right|bottom-left|bottom-right] \
                [--monitor primary|DISPLAYn] [--dwell-ms 100..10000] [--area-px 1..64]\n\
                hot-corner-lock --list-monitors"
            );
            return Ok(None);
        }
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        let value = value.to_str().ok_or("invalid argument encoding")?;
        match flag {
            "--corner" => {
                config.corner = match value {
                    "top-left" => Corner::TopLeft,
                    "top-right" => Corner::TopRight,
                    "bottom-left" => Corner::BottomLeft,
                    "bottom-right" => Corner::BottomRight,
                    _ => return Err(format!("invalid corner: {value}")),
                }
            }
            "--monitor" => {
                config.display = if value == "primary" {
                    None
                } else {
                    let number = value
                        .strip_prefix("DISPLAY")
                        .and_then(|n| n.parse::<u32>().ok())
                        .filter(|&n| n > 0)
                        .ok_or("monitor must be primary or DISPLAYn")?;
                    Some(format!(r"\\.\DISPLAY{number}").encode_utf16().collect())
                }
            }
            "--dwell-ms" => {
                config.dwell = Duration::from_millis(
                    value
                        .parse()
                        .ok()
                        .filter(|n| (100..=10000).contains(n))
                        .ok_or("dwell must be 100..10000 ms")?,
                )
            }
            "--area-px" => {
                config.pixels = value
                    .parse()
                    .ok()
                    .filter(|n| (1..=64).contains(n))
                    .ok_or("area must be 1..64 pixels")?
            }
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }
    Ok(Some(config))
}

struct Monitor {
    rect: Rect,
    name: [u16; 32],
    primary: bool,
}

impl Monitor {
    fn name(&self) -> &[u16] {
        self.name.split(|&c| c == 0).next().unwrap_or_default()
    }
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let mut info = MONITORINFOEXW {
        monitorInfo: MONITORINFO {
            cbSize: size_of::<MONITORINFOEXW>() as u32,
            ..Default::default()
        },
        szDevice: [0; 32],
    };
    // SAFETY: EnumDisplayMonitors supplies the monitor handle. MONITORINFOEXW begins
    // with MONITORINFO and cbSize advertises the full writable allocation.
    if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) } == 0 {
        return 0;
    }
    let RECT {
        left,
        top,
        right,
        bottom,
    } = info.monitorInfo.rcMonitor;
    // SAFETY: monitors() passes an exclusive pointer to a live Vec to this synchronous
    // callback. The callback never retains the pointer or invokes enumeration recursively.
    unsafe { &mut *(data as *mut Vec<Monitor>) }.push(Monitor {
        rect: Rect {
            left,
            top,
            right,
            bottom,
        },
        name: info.szDevice,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    });
    1
}

fn monitors() -> Option<Vec<Monitor>> {
    let mut monitors = Vec::new();
    // SAFETY: Null DC and clipping rectangle request virtual-screen enumeration.
    // The live Vec remains exclusively available to the synchronous callback.
    let ok = unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect_monitor),
            (&mut monitors as *mut Vec<Monitor>) as LPARAM,
        )
    };
    (ok != 0).then_some(monitors)
}

fn area(config: &Config) -> Option<Rect> {
    let monitors = monitors()?;
    let selected = monitors.iter().position(|m| match &config.display {
        Some(name) => m.name() == name,
        None => m.primary,
    })?;
    activation_area(
        monitors[selected].rect,
        monitors
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != selected)
            .map(|(_, m)| m.rect),
        config.corner,
        config.pixels,
    )
}

// Sent broadcasts can run inside GetMessageW. Copyable cells keep the callback
// independent of any borrows held by the polling loop.
thread_local! {
    static RESET: Cell<bool> = const { Cell::new(true) };
    static LOCKED: Cell<bool> = const { Cell::new(false) };
    static DISCONNECTED: Cell<bool> = const { Cell::new(false) };
    static SUSPENDED: Cell<bool> = const { Cell::new(false) };
    static REQUESTED: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_DISPLAYCHANGE | WM_DEVICECHANGE | WM_SETTINGCHANGE => {
            RESET.set(true);
        }
        WM_POWERBROADCAST => {
            match w as u32 {
                PBT_APMSUSPEND => SUSPENDED.set(true),
                PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC => SUSPENDED.set(false),
                _ => return 1,
            }
            RESET.set(true);
            return 1;
        }
        WM_WTSSESSION_CHANGE => {
            match w as u32 {
                WTS_SESSION_LOCK => LOCKED.set(true),
                WTS_SESSION_UNLOCK => {
                    LOCKED.set(false);
                    REQUESTED.set(false);
                }
                WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => DISCONNECTED.set(true),
                WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => DISCONNECTED.set(false),
                _ => (),
            }
            RESET.set(true);
            return 0;
        }
        WM_CLOSE => {
            // SAFETY: This posts a quit message to the current thread's own queue.
            unsafe { PostQuitMessage(0) };
            return 0;
        }
        _ => (),
    }
    // SAFETY: Forward the original Win32 callback arguments without interpreting pointers.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: This guard owns one kernel handle returned by CreateMutexW or OpenProcessToken.
        unsafe { CloseHandle(self.0) };
    }
}

fn require_unelevated() -> io::Result<()> {
    let mut token = null_mut();
    let mut elevation = TOKEN_ELEVATION::default();
    let mut bytes = 0;
    // SAFETY: GetCurrentProcess returns a pseudo-handle. token is writable and
    // receives an owned handle on success. Query writes into a correctly sized
    // TOKEN_ELEVATION and reports its size through bytes.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = OwnedHandle(token);
        if GetTokenInformation(
            token.0,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut bytes,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    if elevation.TokenIsElevated != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "run without elevation",
        ));
    }
    Ok(())
}

fn instance() -> io::Result<Option<OwnedHandle>> {
    let name: Vec<_> = r"Local\HotCornerLock.3A4B3805-B70B-43F3-9D53-C03D94ADC404"
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: The UTF-16 name is NUL terminated. Null attributes use the default
    // security descriptor and a non-inheritable handle. The mutex is never acquired.
    let (handle, error) = unsafe {
        let handle = CreateMutexW(null(), 0, name.as_ptr());
        (handle, GetLastError())
    };
    if handle.is_null() {
        return Err(io::Error::from_raw_os_error(error as i32));
    }
    let guard = OwnedHandle(handle);
    Ok((error != ERROR_ALREADY_EXISTS).then_some(guard))
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: This guard runs on the creating thread and owns a live HWND.
        // SetTimer and WTS registration may have failed. Cleanup then simply fails.
        unsafe {
            KillTimer(self.0, 1);
            WTSUnRegisterSessionNotification(self.0);
            DestroyWindow(self.0);
        }
    }
}

fn window() -> io::Result<Window> {
    let name: Vec<_> = "HotCornerLock".encode_utf16().chain([0]).collect();
    // SAFETY: Null requests the current executable's module. The window class
    // and name are valid throughout the calls. No parent, menu or creation data
    // is supplied. The callback uses no application pointers.
    let hwnd = unsafe {
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module,
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        if module.is_null() || RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        CreateWindowExW(
            0,
            name.as_ptr(),
            name.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        )
    };
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    let window = Window(hwnd);
    // SAFETY: HWND belongs to this thread. A null callback uses WM_TIMER.
    if unsafe { SetTimer(hwnd, 1, POLL_MS, None) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(window)
}

fn register_session(window: &Window) -> io::Result<bool> {
    // SAFETY: The guard owns a live window on this thread. Subscribe only to
    // notifications for the current session.
    if unsafe { WTSRegisterSessionNotification(window.0, NOTIFY_FOR_THIS_SESSION) } != 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    // RPC_S_INVALID_BINDING can occur while Remote Desktop Services starts.
    if error.raw_os_error() == Some(1702) {
        return Ok(false);
    }
    Err(error)
}

fn tick(
    config: &Config,
    detector: &mut Detector,
    region: &mut Option<Rect>,
    refreshed: &mut Option<Instant>,
) {
    if LOCKED.get() || DISCONNECTED.get() || SUSPENDED.get() || REQUESTED.get() {
        return;
    }
    let now = Instant::now();
    let reset = RESET.replace(false);
    if reset || refreshed.is_none_or(|last| now.duration_since(last) >= REFRESH) {
        let next = area(config);
        if reset || next != *region {
            *detector = Detector::default();
        }
        *region = next;
        *refreshed = Some(now);
    }
    let inside = region.and_then(|rect| {
        let mut point = POINT::default();
        // SAFETY: POINT is writable. Failure (including an unavailable input
        // desktop) leaves the sample unknown and disarms the detector.
        (unsafe { GetCursorPos(&mut point) } != 0).then(|| rect.contains(point.x, point.y))
    });
    if detector.sample(now, inside, config.dwell) {
        if area(config) != *region || RESET.get() {
            RESET.set(true);
            return;
        }
        // SAFETY: No arguments or caller-owned resources. Win32 checks whether
        // this process can request a lock on the interactive desktop.
        REQUESTED.set(unsafe { LockWorkStation() } != 0);
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let list = std::env::args_os().skip(1).eq(["--list-monitors"]);
    let config = if list { None } else { parse()? };
    if !list && config.is_none() {
        return Ok(());
    }

    require_unelevated()?;

    // SAFETY: This predefined DPI context is valid on Windows 11. Set it before
    // any window creation or display API use so both coordinates are physical.
    if unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    if list {
        for monitor in monitors().ok_or("monitor enumeration failed")? {
            println!(
                "{} {:?}{}",
                String::from_utf16_lossy(monitor.name()),
                monitor.rect,
                if monitor.primary { " primary" } else { "" }
            );
        }
        return Ok(());
    }
    let Some(_instance) = instance()? else {
        return Ok(());
    };
    let window = window()?;
    let config = config.unwrap();
    let mut detector = Detector::default();
    let mut region = None;
    let mut refreshed = None;
    let mut registered = register_session(&window)?;
    let mut retry_at = Instant::now() + REFRESH;
    loop {
        let mut msg = MSG::default();
        // SAFETY: The message buffer is writable. A null HWND receives messages
        // for the current thread. Only positive return values contain a message.
        match unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } {
            -1 => return Err(io::Error::last_os_error().into()),
            0 => return Ok(()),
            _ => (),
        }
        if msg.hwnd == window.0 && msg.message == WM_TIMER && msg.wParam == 1 {
            if !registered && Instant::now() >= retry_at {
                registered = register_session(&window)?;
                retry_at = Instant::now() + REFRESH;
            }
            if registered {
                tick(&config, &mut detector, &mut region, &mut refreshed);
            }
        } else if msg.message != WM_TIMER {
            // SAFETY: The message came from this thread's queue. No timer
            // procedure pointers are dispatched.
            unsafe { DispatchMessageW(&msg) };
        }
    }
}
