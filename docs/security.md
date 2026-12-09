# Security design and verification

## Runtime contract

- The executable has an embedded `asInvoker` manifest with `uiAccess=false`. It exits if its process token reports elevation or if the elevation check fails. It never requests elevation or enables privileges.
- The process uses a hidden, zero-size top-level window to receive session, power and display notifications. The message loop blocks between 50 ms Win32 timer ticks, with no hooks or timer-resolution override. It skips cursor and display polling while locked, disconnected, suspended or waiting for the result of a submitted lock. There is no tray icon or visible UI.
- The application reads cursor coordinates and monitor rectangles. It performs no input injection, capture, network operations, process creation, startup edits, or application-controlled file or registry access. Explicitly redirected diagnostics can write to the handles the caller supplies. Windows and its runtime can perform their own bookkeeping and initialization.
- Per-monitor DPI awareness v2 is set before window creation and display queries. Signed virtual-screen positions and half-open rectangles permit monitors left of or above the primary. The requested square is clipped to the selected display bounds. The corner is disabled if the square or its one-pixel outward extension intersects a neighboring display. Enumeration can include pseudo-monitors, so coincident rectangles also disable the corner.
- A session-local named mutex, created with the caller’s default security descriptor and a non-inheritable handle, exists for the process lifetime. Its name is predictable, so a process in the same session with sufficient access can pre-create it and prevent startup. The mutex is an instance guard. Windows user/session boundaries and normal OS access controls govern the process.
- Cursor polling begins after current-session notification registration succeeds. An unavailable cursor sample, a sample gap over 250 ms, a display change, a suspend/resume transition or a session transition clears pending dwell and requires an outside sample. The utility refreshes display geometry on display/device/settings notification and at least every two seconds during active polling, and validates the target again immediately before requesting a lock. A transient move out and back between two polls can be missed. Windows timer scheduling can extend the observed dwell.
- `LockWorkStation` returns immediately after initiating an asynchronous lock request. On synchronous failure, exiting and reentering the corner permits a retry. On successful submission, the process waits for a session unlock event before arming again. If Windows accepts the request but fails to lock or deliver the event, manually locking and unlocking or restarting the process restores operation. Verify this recovery in the target environment.
- There is no Windows logon integration beyond the user-created Startup shortcut. The release executable is unpacked. Source, lockfile, release configuration and build tools are intended to be reviewed before publishing.

## Application Win32 calls

| Calls | Purpose |
| --- | --- |
| `GetCurrentProcess`, `OpenProcessToken`, `GetTokenInformation` | Read only the elevation state of the current process. The requested token access is `TOKEN_QUERY`. |
| `CreateMutexW`, `GetLastError`, `CloseHandle` | Enforce per-session uniqueness, read Win32 error codes, and close token and mutex handles. |
| `SetProcessDpiAwarenessContext` | Establish the PMv2 coordinate context. |
| `EnumDisplayMonitors`, `GetMonitorInfoW` | Read virtual-screen monitor geometry, primary flag and GDI device names. |
| `GetModuleHandleW`, `RegisterClassW`, `CreateWindowExW`, `DestroyWindow` | Create and clean up the hidden notification window on the current thread. |
| `GetMessageW`, `DispatchMessageW`, `DefWindowProcW`, `PostQuitMessage` | Block for notifications, dispatch ordinary messages, use default handling where applicable, and leave the loop on close. |
| `SetTimer`, `KillTimer` | Deliver low-priority `WM_TIMER` polling messages and clean up the timer. No timer callback pointer is dispatched. |
| `WTSRegisterSessionNotification`, `WTSUnRegisterSessionNotification` | Subscribe and unsubscribe to lock, unlock, connection and disconnection events for the running session. An RPC binding error during service startup is retried while polling remains disabled. |
| `GetCursorPos` | Obtain a screen-coordinate cursor sample on the calling thread’s input desktop. Failed samples disarm the detector. |
| `LockWorkStation` | Request Windows session locking on the interactive desktop. |

Reviewed the Microsoft Docs source for the core API contracts, including the input-desktop restriction, asynchronous lock semantics, session registration startup failure, and how DPI context and display APIs locate monitor geometry. The notification and power assumptions are included in the interactive test plan.

- [GetCursorPos](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getcursorpos) · [LockWorkStation](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-lockworkstation) · [WTSRegisterSessionNotification](https://learn.microsoft.com/en-us/windows/win32/api/wtsapi32/nf-wtsapi32-wtsregistersessionnotification) · [WM_WTSSESSION_CHANGE](https://learn.microsoft.com/en-us/windows/win32/termserv/wm-wtssession-change)
- [SetProcessDpiAwarenessContext](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setprocessdpiawarenesscontext) · [DPI awareness context](https://learn.microsoft.com/en-us/windows/win32/hidpi/dpi-awareness-context) · [EnumDisplayMonitors](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumdisplaymonitors) · [GetMonitorInfoW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmonitorinfow)
- [CreateMutexW](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createmutexw) · [Kernel object namespaces](https://learn.microsoft.com/en-us/windows/win32/termserv/kernel-object-namespaces) · [SetTimer](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-settimer) · [WM_TIMER](https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-timer) · [WM_POWERBROADCAST](https://learn.microsoft.com/en-us/windows/win32/power/wm-powerbroadcast) · [WM_DISPLAYCHANGE](https://learn.microsoft.com/en-us/windows/win32/gdi/wm-displaychange)

## Build inputs and imports

The only direct crate is Microsoft’s `windows-sys 0.61.2`, which provides raw Win32 bindings. Its only transitive crate is `windows-link 0.2.1`, which supplies linkage macros. Both are pinned by checksum in `Cargo.lock`. The chosen features mirror the native API table. `Win32_Security` supplies the elevation check and the mutex constructor’s security attributes type. Neither crate runs a Cargo build script. Rust’s standard library provides parsing, time, collections and diagnostics. The manifest compiler, Python SBOM generator, and release tools run at build time.

The [full observed report](observed-windows-pe.txt) includes every static import. The Windows x64 GUI-subsystem PE had an application manifest, ASLR with high-entropy VA and NX compatibility. Application imports match the table. Runtime imports include heap and unwind support, command-line/environment and stdio, and Windows inbox UCRT API sets. Rust and CRT startup and support code also import routines such as `CreateFileW`, `GetProcAddress` and `VirtualProtect`. Those imports do not establish which calls occur at runtime. There were no socket DLLs or separate VC++/MinGW redistributable DLLs in the import table. A Windows trace is needed to verify runtime behavior.

The workflow pins Actions to commit SHAs and gives write permissions only to the OIDC attestation and release jobs that need them. The executable, checksum file and SBOM are provenance subjects. CI runs clean builds under different source paths and compares the output bytes before publishing. The compiler and LLVM-MinGW release are pinned. The GitHub runner OS image receives updates, and same-host equality does not establish equality across runner images.

## Observations

| Check | Result |
| --- | --- |
| Toolchain | Rust 1.94.0 (`4a4ef493e3a1488c6e321570238084b38948f6db`), rustc LLVM 21.1.8, LLVM-MinGW 20261202 UCRT, LLD 23.1.7 (`6532c21545b74e8dbc62183785d397da73e2442e`), Debian 13.7 x64 |
| Automated tests | 3 passed on Linux. MSVC and GNU LLVM Windows-target code and test targets passed Clippy with warnings denied. The workflow passed actionlint and the SBOM passed CycloneDX 1.6 schema validation. |
| Windows executable size | 302,080 bytes, measured on the cross-built release candidate. |
| Reproducibility | Two preliminary clean LLD link outputs differed only in the PE timestamp. Two clean builds of the final candidate from different absolute source directories with `--no-insert-timestamp` matched byte for byte. SHA-256 `c29176ca33ae4a4151ef8f20065872b0a966482655c56c9fc2fba95d5e398d8f`. |
| Windows idle CPU | A user measured 0.078 and 0.063 process CPU seconds in two two-minute runs of v0.1.0 on Windows 11. These correspond to approximately 0.065% and 0.053% of one logical processor, respectively. Machine-wide CPU usage depends on the logical processor count. |
| Windows smoke test | User-reported pass for v0.1.0 on Windows 11. A quick pass through the default corner left Windows unlocked, dwelling locked the session, and the corner rearmed after the pointer moved out following unlock. |
| Windows idle memory | A user-reported PowerShell snapshot of v0.1.0 on Windows 11 showed 9.44 MiB working set (resident memory, including shared pages) and 1.31 MiB private committed memory. |
| Remaining Windows measurements and tests | Battery impact remains unmeasured. The full [manual validation plan](windows-test.md) remains pending. |
| GitHub integration | Workflow configured. Attestation, publication and reproduction on a GitHub-hosted runner are pending a repository and release tag. |
