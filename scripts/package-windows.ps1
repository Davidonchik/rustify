$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = (Select-String '^version = "([^"]+)"' "$root/Cargo.toml").Matches[0].Groups[1].Value
$out = New-Item -ItemType Directory -Force -Path "$root/dist/windows"
$portable = Join-Path $out "Rustify-$version-windows-x86_64.exe"
$setup = Join-Path $out "Rustify-$version-windows-x86_64-Setup.exe"
Copy-Item "$root/target/release/Rustify.exe" $portable -Force
Copy-Item $portable $setup -Force
Copy-Item "$root/docs/licensing-v1/LICENSES/Onest-OFL.txt" "$out/Onest-OFL.txt" -Force
Copy-Item "$root/docs/licensing-v1/LICENSE.md" "$out/RUSTIFY-LICENSE.md" -Force
Copy-Item "$root/docs/licensing-v1/THIRD-PARTY-NOTICES.md" "$out/THIRD-PARTY-NOTICES.md" -Force
$licenses = Join-Path $out "licenses"
Remove-Item $licenses -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $licenses | Out-Null
Copy-Item "$root/LICENSE" (Join-Path $licenses "LICENSE") -Force
Copy-Item "$root/docs/licensing-v1/LICENSE.md" (Join-Path $licenses "RUSTIFY-LICENSE.md") -Force
Copy-Item "$root/docs/licensing-v1/THIRD-PARTY-NOTICES.md" (Join-Path $licenses "THIRD-PARTY-NOTICES.md") -Force
Copy-Item "$root/docs/licensing-v1/LICENSES" (Join-Path $licenses "LICENSES") -Recurse -Force
foreach ($doc in @("LICENSE.md", "scope.json", "BUILD.txt")) {
    Copy-Item "$root/docs/licensing-v1/$doc" (Join-Path $licenses $doc) -Force
}
$zip = Join-Path $out "Rustify-$version-licenses.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $licenses "*") -DestinationPath $zip -Force
# Setup removes this trailer when it installs the portable payload.
[IO.File]::AppendAllText($setup, "Rustify.Setup.v1", [Text.Encoding]::ASCII)
Get-Item $portable, $setup
