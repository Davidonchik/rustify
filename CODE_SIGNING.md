# Code signing policy

This policy covers Rustify Windows release artifacts. The base is MIT. The Rustify Public Source and Binary License v1.0 covers the contributions listed in Schedule A.1. Packaged resources have [separate terms](docs/licensing-v1/THIRD-PARTY-NOTICES.md).

Signing requires a plan explicitly authorized for these mixed-license builds and the release configuration described below. Otherwise Windows artifacts remain unsigned.

## Signed artifacts

- `Rustify-<version>-windows-x86_64.exe` — portable executable
- `Rustify-<version>-windows-x86_64-Setup.exe` — installer

Only artifacts built and packaged by the public GitHub Actions workflow in this repository on GitHub-hosted runners are submitted for signing. Local builds and builds from forks are not signed.

## Build and signing process

- Releases are built from this public repository on a version tag by `.github/workflows/release.yml`.
- The Windows job runs on a GitHub-hosted `windows-latest` runner, builds with `cargo build --locked --release --workspace`, and packages the artifacts with `scripts/package-windows.ps1`.
- The unsigned Windows executables are uploaded as a GitHub Actions artifact and submitted to SignPath.io through the official GitHub connector (`signpath/github-action-submit-signing-request@v3`). The signed executables are uploaded as the artifact published in the GitHub Release.
- The SignPath project's artifact configuration signs both PE files inside the uploaded ZIP archive; its XML is kept in `.github/signpath/windows-artifact-config.xml`.
- The release workflow requires SIGNPATH_MIXED_LICENSE_APPROVED=true after independent plan approval and reads `SIGNPATH_API_TOKEN` from GitHub secrets and `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`, `SIGNPATH_SIGNING_POLICY_SLUG` from GitHub repository variables. Without them, the unsigned Windows build is published instead.
- The private signing key is held by SignPath in its HSM and never leaves SignPath. No private key or signing certificate is stored in this repository or in GitHub secrets.
- Every signing request is manually reviewed and approved by the maintainer in SignPath before the signed artifacts are published to GitHub Releases.

## Team and approvals

This is a single-maintainer project:

- Author, maintainer, reviewer and release approver: [Davidonchik](https://github.com/Davidonchik)

Pull requests from external contributors are reviewed by the maintainer before merging. The maintainer approves every release and every SignPath signing request.

## Privacy

Rustify does not include telemetry. Network connections, stored data and privacy details are described in the [Data and privacy](README.md#data-and-privacy) section of the README.

## Licensing and signing

Check eligibility for the complete package, including noncommercial components, against the [signing provider’s terms](https://signpath.org/terms). A change in the source license alone does not establish eligibility.
