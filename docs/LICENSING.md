# Rustify licensing and release checks

## Project code and history

The Rustify base and ordinary fixes use [MIT](../LICENSE). The maintainer makes the maintainer's own previously restricted code in this tree available under MIT except for the original contributions listed in Schedule A.1, currently the PlayPlay engine in `crates/rustify-core/src/playplay/block.rs`, `crates/rustify-core/src/playplay/mod.rs` and `crates/rustify-core/src/playplay/winvm.rs`, and `crates/rustify/src/winter.rs` and `crates/rustify/src/winter/snow.rs`. The [Rustify Public Source and Binary License v1.0](licensing-v1/LICENSE.md) permits private builds and personal noncommercial use. Carry the original notices forward. No earlier MIT grant is withdrawn and other authors retain their rights.

[v0.2.3](https://github.com/Davidonchik/rustify/releases/tag/v0.2.3) was published with a root MIT license. The [historical terms](https://github.com/Davidonchik/rustify/blob/bd8e5cec8d2afaebafe30c88f281ce40dbdca928/docs/licensing-v1/LICENSE.md) appeared at the tag `license-v1-start`. The root MIT notice was still present at merge f203403. The 2027-01-01 revision of the Rustify license covers only the original contributions in Schedule A.1 and their compiled form. The base keeps its MIT terms. Third-party notices remain in effect. No new acceptance is required. Earlier tags and published files are unchanged.

## Distribution review

- Read the [component register](licensing-v1/THIRD-PARTY-NOTICES.md). In particular, check the origin and notices for the PlayPlay resources derived from the Windows Spotify 1.3.14.3042 client, images and embedded assets, font notices, and the actual dependencies on each target. Do not treat the whole executable as MIT.
- Keep the modified Symphonia decoder and its notices available at the exact source commit listed in each published RUSTIFY-RELEASE.json. Verify that recipients can obtain those sources. Retain the MIT notice and all applicable third-party notices when redistributing.
- Compare incoming changes with earlier branches, PRs and releases. Keep third-party rights intact and get clarification or remove code where distribution rights cannot be established. A Git author name or matching line alone does not establish permission.
- To add a protected contribution, verify authorship and earlier grants first. Update Schedule A.1, the root guide, both README files, the source headers and COVERED_PATHS together. Keep the same Rustify license for all listed contributions. A new file or feature is never covered automatically.
- [scope.json](licensing-v1/scope.json) is a distribution review record for the delta from f2034037bcfe8d8c7f9a217f61ccf9cd31c3b2f0. It is not a license. Use `python scripts/licensing.py proposal --staged` for the staged tree. Classify reviewed entries as `mit`, `covered` (only material in Schedule A.1), `preserved` or `separate` with a description and the basis for the classification. Leave unresolved items pending. Record the reviewer and the component review reference only after verification. Never store private agreements in the repository.

## Verification

Run `python scripts/licensing.py source`, `python scripts/test_licensing.py` and `cargo test --locked --workspace`. Run `python scripts/licensing.py check` against the clean release commit. The official workflow stamps BUILD.txt in disposable checkouts and verifies the packaged documents and asset set. An artifact becomes public only when its GitHub Release is published. Preserve published files and tags.

Use Settings → View license or `Rustify --license` to read the MIT and Rustify terms and save the complete offline bundle. Run `rustify-cli --license` to print all documents. The historical folder name licensing-v1 is retained for existing package scripts and links.
