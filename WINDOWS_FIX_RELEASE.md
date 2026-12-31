# Rustify 0.2.3 Windows fix

This prerelease contains the Windows startup fixes in both Setup and portable packages. It is built with the Windows diagnostics feature so a crash log is written beside the executable.

## Downloads

- `Rustify-0.2.3-windows-x86_64-Setup.exe` — per-user Setup/installer package.
- `Rustify-0.2.3-windows-x86_64.exe` — portable package; no installer is required.

## Fixes and validation

- The MinGW cross-build is forced through Rust's LLD linker, and both PE files are checked for corrupt executable relocations.
- Soft-image pipeline creation is deferred until needed, and a crashed graphics backend can fall back to Vulkan or software rendering on a later launch.
- The exact portable and Setup executables pass the Windows startup smoke tests, including beside-the-executable diagnostic logs.
- The affected AMD Dx12 path was confirmed working by the user. A GitHub-runner smoke pass is not a substitute for testing another affected AMD driver.

## Update-link limitation

The built-in app update link was **not** patched. It still checks the original `Davidonchik/rustify` repository's latest-release feed, not this fork. This 0.2.3 fix release therefore does not fix future upstream releases: if the original repository owner does not add these fixes, Rustify 0.2.4 and newer can still crash on the affected AMD Dx12 path.
