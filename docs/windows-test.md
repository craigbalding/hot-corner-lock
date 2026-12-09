# Manual Windows 11 x64 validation

Use a Windows 11 x64 desktop with a standard-user interactive session and two monitors that support different scaling. Record Windows build, hardware, driver, scale, arrangement, executable SHA-256 and exact arguments. Run the tests on the release artifact you intend to use. Keep work saved because several cases lock, sign out, or suspend the machine.

| Case | Expected observation |
| --- | --- |
| Launch with defaults while the pointer is already in the corner | No visible console or application window. Longer than 500 ms in the corner does nothing until an outside sample, followed by a fresh entry. |
| Default dwell and cancellation | Pause in the exposed top-right corner of the primary display to lock. Sweep through it or leave before the configured dwell elapses and stay unlocked. Use a longer dwell argument to make timing checks easier. Repeat entries on every configured corner. |
| Exact area | Configure a 1 px corner and test one adjacent pixel and the corner pixel itself at 100%, 150% and 200% scale. Repeat with the default 3 px and a larger area. |
| Monitor selection and negative coordinates | Place the second monitor to the left, above, and at an offset. Use `--list-monitors` and select its GDI device name. Verify the same corner on the nonselected monitor does nothing. |
| Shared edges | Put a monitor directly to the right, directly above, and diagonally at the selected top-right corner. Cross the seam slowly, pausing longer than the dwell in the seam. Verify no lock. Shift the neighbor clear of the area and verify the corner works. |
| Topology changes | While the process remains running, disconnect and reconnect the selected monitor, change its resolution and scale, switch the primary display, and use Extend/Duplicate. Confirm missing or overlaid targets go idle, and an exposed target rearms after leaving. Repeat while dwelling. |
| Lock/unlock | Trigger a lock, keep the pointer parked, then unlock using the keyboard. Wait past the dwell with the pointer inside. Verify it only locks after moving outside and entering again. Repeat using an external Win+L lock, then try a disconnected/reconnected RDP session if in scope. |
| Sleep/resume | Suspend before completing a long dwell. Resume with the pointer in the same corner. Check that the time asleep did not count and that exiting and reentering restores locking. Test Modern Standby if available. |
| Session duplicates | Launch twice, including from the Startup shortcut, and check Task Manager Details for one process in that session. If a separate signed-in user session is available, check that it can run its own instance. |
| Privileges and lifecycle | Launch normally under a standard account. If an elevated test shell is available, explicitly launch there and verify that the process exits. Test sign-in startup, optional Settings toggle, shortcut removal, Task Manager termination and uninstall. |
| Runtime activity | Trace a start, idle period, lock/unlock, and stop with Process Monitor filtered to the executable PID and network capture or Windows network tracing correlated with the PID. Record file, registry, TCP/UDP and process events, separating OS/runtime activity and explicit diagnostic redirection from application writes. Check that it does not start child processes or access the network. Trace tools may require administrative rights. Keep the utility under the standard account. |

## CPU and memory measurement

Use a regular PowerShell session while exactly one instance is running. Leave the pointer outside the corner. Let startup settle for 15 seconds, then sample over two minutes and repeat at least three times. Report the machine configuration and every sample or the range. CPU percent below is averaged over all logical processors. Working set includes shared pages. Private committed memory is a different quantity, so record both.

```powershell
$p = Get-Process -Name hot-corner-lock
if (@($p).Count -ne 1) { throw 'Expected one running instance' }
$id = $p.Id
$clock = [Diagnostics.Stopwatch]::StartNew()
$startCpu = $p.CPU
Start-Sleep -Seconds 120
$p = Get-Process -Id $id
[pscustomobject]@{
  ElapsedSeconds = $clock.Elapsed.TotalSeconds
  ProcessCpuSeconds = $p.CPU - $startCpu
  MachineCpuPercent = 100 * ($p.CPU - $startCpu) /
    ($clock.Elapsed.TotalSeconds * [Environment]::ProcessorCount)
  WorkingSetMiB = $p.WorkingSet64 / 1MB
  PrivateMiB = $p.PrivateMemorySize64 / 1MB
}
(Get-Item -LiteralPath $p.Path).Length
```

Record unexpected locks, suspected missed notifications, CPU outliers, memory readings and any Windows security policy that prevented the test.
