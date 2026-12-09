# Hot Corner Lock

A small Windows 11 x64 utility that locks your session when the pointer dwells in a configured display corner. It’s for Mac users whose Hot Corners muscle memory follows them to Windows.

Run `hot-corner-lock.exe` as a standard user. The default is the primary monitor’s top-right 3×3 physical pixels with a 500 ms dwell. Move outside the corner after launch or unlock, then enter and pause. The process runs in the background without a window or console.

## Configure

Pass options as shortcut arguments or when launching the executable.

| Option | Values | Default |
| --- | --- | --- |
| `--corner` | `top-left`, `top-right`, `bottom-left`, `bottom-right` | `top-right` |
| `--monitor` | `primary` or the Windows display device name without the prefix, such as `DISPLAY2` | `primary` |
| `--dwell-ms` | 100–10000 | 500 |
| `--area-px` | 1–64 physical pixels on each side | 3 |

Windows can reassign device names when hardware or drivers change. Use `--list-monitors` to check the available names and coordinates. Display numbers in Windows Settings can differ. The GUI-subsystem executable writes diagnostics to explicitly redirected handles. In a regular PowerShell session, from the executable directory, run the following and read `monitors.txt`.

```powershell
Start-Process -FilePath .\hot-corner-lock.exe -ArgumentList '--list-monitors' -Wait -RedirectStandardOutput .\monitors.txt -RedirectStandardError .\errors.txt
Get-Content .\monitors.txt
```

If the selected display is absent, the utility waits for it. If another display touches the selected activation area on an outward edge or diagonal, the entire corner is disabled. Choose an exposed corner for that layout. The default follows the current primary display.

## Run at sign-in

1. Place the executable in a permanent directory you control, for example `%LOCALAPPDATA%\Programs\HotCornerLock`.
2. Press **Win+R**, enter `shell:startup`, and create a shortcut in the folder that opens. Use the full path to the executable. In shortcut **Properties → Target**, quote that path and put optional arguments after it. For example, replace the user and path as appropriate:

   ```text
   "C:\Users\Alex\AppData\Local\Programs\HotCornerLock\hot-corner-lock.exe" --corner bottom-left --monitor DISPLAY2 --dwell-ms 750 --area-px 4
   ```

3. Double-click the shortcut to start immediately, or sign out and back in to test automatic startup. Use **Settings → Apps → Startup** to turn off the entry if Windows lists it. Removing the shortcut also disables automatic startup.
4. To stop the running utility, use **Task Manager → Details**, select `hot-corner-lock.exe`, and choose **End task**.
5. To uninstall, end the process and delete the shortcut and executable. Remove the directory if you created it solely for this utility.

[Windows startup guidance](https://support.microsoft.com/en-us/windows/configure-startup-applications-in-windows-115a420a-0bff-4a6f-90e0-1934c844e473)

## Verify a release or rebuild

Use a current GitHub CLI. Pick the expected public repository, tag and commit independently of the downloaded assets. From the directory with the release files, run the following in Bash with GNU coreutils. Verify the executable, checksum file and SBOM against the expected release workflow, then check every downloaded file against the authenticated checksum list.

```bash
repo=OWNER/REPOSITORY
tag=v0.1.0
commit=EXPECTED_FULL_COMMIT_SHA
for file in hot-corner-lock.exe SHA256SUMS sbom.cdx.json; do
  gh attestation verify "$file" --repo "$repo" \
    --signer-workflow "$repo/.github/workflows/build.yml" \
    --source-ref "refs/tags/$tag" --source-digest "$commit" --deny-self-hosted-runners
done
sha256sum --check SHA256SUMS
```

Check out the verified commit on x86-64 Linux. Install Rustup and use the repository-pinned Rust 1.94.0. The release builder uses Ubuntu 24.04, LLVM-MinGW UCRT distribution 20261202, and LLD. The fetch script verifies the linker archive’s pinned SHA-256 before extraction.

```bash
rustup target add x86_64-pc-windows-gnullvm
tools/fetch-linker.sh /tmp/hot-corner-toolchain
export PATH="/tmp/hot-corner-toolchain/llvm-mingw-20261202-ucrt-ubuntu-22.04-x86_64/bin:$PATH"
cargo test --locked
tools/build.sh
sha256sum target/x86_64-pc-windows-gnullvm/release/hot-corner-lock.exe
```

Compare that digest with the attested checksum. Release artifacts include the complete PE import and resource listing, build environment, same-run rebuild comparison and CycloneDX SBOM. The SBOM lists the locked Cargo graph, Rust standard library, and LLVM-MinGW runtime objects. Windows-provided DLLs are recorded in the PE listing.

[GitHub artifact attestation verification](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/verify-artifact-attestations)

See [security design and verification results](docs/security.md), the [observed PE report](docs/observed-windows-pe.txt), and the [interactive Windows 11 test plan](docs/windows-test.md).
