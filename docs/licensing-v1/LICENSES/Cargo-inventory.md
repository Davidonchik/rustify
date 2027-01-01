# Rustify dependency inventory · 1.0

This snapshot lists all 520 registry packages in [Cargo.lock](https://github.com/Davidonchik/rustify/blob/8e735ca55ae3baf5ad3df8a71b4b633b2edb4bbb/Cargo.lock) across targets, including optional, build and test dependencies. A row does not establish inclusion in a particular executable. Local packages are documented in the [component register](../THIRD-PARTY-NOTICES.md).

Licenses are manifest declarations. Each package link points to its versioned source listing. Search [Cargo notices](Cargo-notices.txt) for the identifier after each filename to read the corresponding copyright and permission text. Identifiers are the first 16 hexadecimal digits of the SHA-256 digest of each original file. Identical texts appear once. No choice among alternative licenses is implied.

The scan covers top-level license, copying, copyright, notice and unlicense files. 67 packages require separate checks for notices outside those filenames. Nested or bundled code and release-specific dependencies require further review. No Rustify-specific patch to a registry package is assumed. The local Vorbis override is listed separately.

| Package and source | License as declared | Notice files and text identifiers |
| --- | --- | --- |
| [ab_glyph 0.2.33](https://docs.rs/crate/ab_glyph/0.2.33/source/) | Apache-2.0 | LICENSE #a6cba85bc92e0cff |
| [ab_glyph_rasterizer 0.1.10](https://docs.rs/crate/ab_glyph_rasterizer/0.1.10/source/) | Apache-2.0 | LICENSE #a6cba85bc92e0cff |
| [accesskit 0.25.2](https://docs.rs/crate/accesskit/0.25.2/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [accesskit_atspi_common 0.21.2](https://docs.rs/crate/accesskit_atspi_common/0.21.2/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [accesskit_consumer 0.39.3](https://docs.rs/crate/accesskit_consumer/0.39.3/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [accesskit_ios 0.3.0](https://docs.rs/crate/accesskit_ios/0.3.0/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [accesskit_macos 0.27.3](https://docs.rs/crate/accesskit_macos/0.27.3/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [accesskit_unix 0.24.2](https://docs.rs/crate/accesskit_unix/0.24.2/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [accesskit_windows 0.35.3](https://docs.rs/crate/accesskit_windows/0.35.3/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [accesskit_winit 0.34.3](https://docs.rs/crate/accesskit_winit/0.34.3/source/) | Apache-2.0 | Review source headers and upstream notices |
| [adler2 2.0.1](https://docs.rs/crate/adler2/2.0.1/source/) | 0BSD OR MIT OR Apache-2.0 | LICENSE-0BSD #861399f8c21c042b, LICENSE-APACHE #8ada45cd9f843acf, LICENSE-MIT #23f18e03dc49df91 |
| [ahash 0.8.17](https://docs.rs/crate/ahash/0.8.17/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #0444c6991eead682 |
| [aho-corasick 1.1.5](https://docs.rs/crate/aho-corasick/1.1.5/source/) | Unlicense OR MIT | COPYING #01c266bced4a434d, LICENSE-MIT #0f96a83840e146e4, UNLICENSE #7e12e5df4bae12cb |
| [allocator-api2 0.2.22](https://docs.rs/crate/allocator-api2/0.2.22/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #20fe7b00e904ed69, LICENSE-MIT #36516aefdc84c5d5 |
| [alsa 0.11.0](https://docs.rs/crate/alsa/0.11.0/source/) | Apache-2.0/MIT | LICENSE-APACHE #0d542e0c8804e39a, LICENSE-MIT #3cc33f8e76680b9c |
| [alsa-sys 0.4.0](https://docs.rs/crate/alsa-sys/0.4.0/source/) | MIT | LICENSE #219766b3420f49f6 |
| [android-activity 0.6.2](https://docs.rs/crate/android-activity/0.6.2/source/) | MIT OR Apache-2.0 | LICENSE #9885fa029a2925a4, LICENSE-APACHE #a6cba85bc92e0cff, LICENSE-MIT #508a77d2e7b51d98 |
| [android_system_properties 0.1.7](https://docs.rs/crate/android_system_properties/0.1.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #216486f29671a426, LICENSE-MIT #80f275e90d799911 |
| [anyhow 1.0.105](https://docs.rs/crate/anyhow/1.0.105/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [arboard 3.7.0](https://docs.rs/crate/arboard/3.7.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE.txt #0d542e0c8804e39a, LICENSE-MIT.txt #f35468024534e0f4 |
| [arrayref 0.3.9](https://docs.rs/crate/arrayref/0.3.9/source/) | BSD-2-Clause | LICENSE #1bc7e6f475b3ec99 |
| [arrayvec 0.7.9](https://docs.rs/crate/arrayvec/0.7.9/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #4da95ec4ecb65b73 |
| [as-raw-xcb-connection 1.0.1](https://docs.rs/crate/as-raw-xcb-connection/1.0.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #9520ccef8aacc5e4 |
| [ash 0.38.0+1.3.281](https://docs.rs/crate/ash/0.38.0+1.3.281/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #0e8a410375e1ee5c, LICENSE-MIT #c733ccf8ab25df17 |
| [async-broadcast 0.7.2](https://docs.rs/crate/async-broadcast/0.7.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #e4705ddab847449a, LICENSE-MIT #24e5860bf589d850 |
| [async-channel 2.5.0](https://docs.rs/crate/async-channel/2.5.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [async-executor 1.14.1](https://docs.rs/crate/async-executor/1.14.1/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [async-io 2.7.0](https://docs.rs/crate/async-io/2.7.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [async-lock 3.5.0](https://docs.rs/crate/async-lock/3.5.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [async-process 2.6.0](https://docs.rs/crate/async-process/2.6.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [async-recursion 1.2.0](https://docs.rs/crate/async-recursion/1.2.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #b8601fc79bdf8d80, LICENSE-MIT #cdbd06e25b8c9c5d |
| [async-signal 0.2.15](https://docs.rs/crate/async-signal/0.2.15/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [async-task 4.7.1](https://docs.rs/crate/async-task/4.7.1/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [async-trait 0.1.92](https://docs.rs/crate/async-trait/0.1.92/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [atomic-waker 1.1.2](https://docs.rs/crate/atomic-waker/1.1.2/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91, LICENSE-THIRD-PARTY #6226d0632e2e1a80 |
| [atspi 0.29.0](https://docs.rs/crate/atspi/0.29.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE2.txt #50e6751797c50ded, LICENSE-MIT.txt #a94bf521d21b7db9 |
| [atspi-common 0.13.0](https://docs.rs/crate/atspi-common/0.13.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE2.txt #50e6751797c50ded, LICENSE-MIT.txt #a94bf521d21b7db9 |
| [atspi-proxies 0.13.0](https://docs.rs/crate/atspi-proxies/0.13.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE2.txt #50e6751797c50ded, LICENSE-MIT.txt #a94bf521d21b7db9 |
| [autocfg 1.5.2](https://docs.rs/crate/autocfg/1.5.2/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #27995d58ad5c1145 |
| [base64 0.22.1](https://docs.rs/crate/base64/0.22.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #0dd882e53de11566 |
| [base64 0.23.1](https://docs.rs/crate/base64/0.23.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #ab499c75a0f0da8e |
| [bit-set 0.10.0](https://docs.rs/crate/bit-set/0.10.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #8173d5c29b4f956d, LICENSE-MIT #6b56ddc7cd80419e |
| [bit-vec 0.9.1](https://docs.rs/crate/bit-vec/0.9.1/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #8173d5c29b4f956d, LICENSE-MIT #f51ac2c59a222f74 |
| [bitflags 1.3.2](https://docs.rs/crate/bitflags/1.3.2/source/) | MIT/Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #6485b8ed310d3f03 |
| [bitflags 2.13.2](https://docs.rs/crate/bitflags/2.13.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #6485b8ed310d3f03 |
| [block-buffer 0.10.4](https://docs.rs/crate/block-buffer/0.10.4/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a9040321c3712d8f, LICENSE-MIT #d5c22aa3118d240e |
| [block2 0.5.1](https://docs.rs/crate/block2/0.5.1/source/) | MIT | Review source headers and upstream notices |
| [block2 0.6.2](https://docs.rs/crate/block2/0.6.2/source/) | MIT | Review source headers and upstream notices |
| [blocking 1.6.2](https://docs.rs/crate/blocking/1.6.2/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [bumpalo 3.20.3](https://docs.rs/crate/bumpalo/3.20.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #65f94e99ddaf4f5d |
| [bytemuck 1.25.2](https://docs.rs/crate/bytemuck/1.25.2/source/) | Zlib OR Apache-2.0 OR MIT | LICENSE-APACHE #e3ba223bb1423f0a, LICENSE-MIT #9df9ba60a11af705, LICENSE-ZLIB #84b34dd7608f7fb9 |
| [bytemuck_derive 1.12.1](https://docs.rs/crate/bytemuck_derive/1.12.1/source/) | Zlib OR Apache-2.0 OR MIT | LICENSE-APACHE #e3ba223bb1423f0a, LICENSE-MIT #9df9ba60a11af705, LICENSE-ZLIB #84b34dd7608f7fb9 |
| [byteorder 1.5.1](https://docs.rs/crate/byteorder/1.5.1/source/) | Unlicense OR MIT | COPYING #01c266bced4a434d, LICENSE-MIT #0f96a83840e146e4, UNLICENSE #7e12e5df4bae12cb |
| [byteorder-lite 0.1.0](https://docs.rs/crate/byteorder-lite/0.1.0/source/) | Unlicense OR MIT | LICENSE-MIT #0f96a83840e146e4, UNLICENSE #7e12e5df4bae12cb |
| [bytes 1.12.2](https://docs.rs/crate/bytes/1.12.2/source/) | MIT | LICENSE #45f522cacecb1023 |
| [calloop 0.13.0](https://docs.rs/crate/calloop/0.13.0/source/) | MIT | LICENSE.txt #4b71658d3410d813 |
| [calloop-wayland-source 0.3.0](https://docs.rs/crate/calloop-wayland-source/0.3.0/source/) | MIT | LICENSE.txt #e7ed841a425ba764 |
| [cc 1.15.0](https://docs.rs/crate/cc/1.15.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [cfg-if 1.0.5](https://docs.rs/crate/cfg-if/1.0.5/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [cfg_aliases 0.2.2](https://docs.rs/crate/cfg_aliases/0.2.2/source/) | MIT | LICENSE #31b94860253d8ec7, NOTICES.md #1e2b7ade3fb22813 |
| [chacha20 0.10.2](https://docs.rs/crate/chacha20/0.10.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a9040321c3712d8f, LICENSE-MIT #b8c6939380a400f5 |
| [claxon 0.4.3](https://docs.rs/crate/claxon/0.4.3/source/) | Apache-2.0 | license #cfc7749b96f63bd3 |
| [clipboard-win 5.5.0](https://docs.rs/crate/clipboard-win/5.5.0/source/) | BSL-1.0 | Review source headers and upstream notices |
| [codespan-reporting 0.13.1](https://docs.rs/crate/codespan-reporting/0.13.1/source/) | Apache-2.0 | LICENSE #c71d239df91726fc |
| [concurrent-queue 2.5.0](https://docs.rs/crate/concurrent-queue/2.5.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [core-foundation 0.10.1](https://docs.rs/crate/core-foundation/0.10.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #62065228e42caebc |
| [core-foundation 0.9.4](https://docs.rs/crate/core-foundation/0.9.4/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #62065228e42caebc |
| [core-foundation-sys 0.8.7](https://docs.rs/crate/core-foundation-sys/0.8.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #62065228e42caebc |
| [core-graphics 0.23.2](https://docs.rs/crate/core-graphics/0.23.2/source/) | MIT OR Apache-2.0 | COPYRIGHT #ec82b96487e9e778, LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #62065228e42caebc |
| [core-graphics-types 0.1.3](https://docs.rs/crate/core-graphics-types/0.1.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #62065228e42caebc |
| [core_detect 1.0.0](https://docs.rs/crate/core_detect/1.0.0/source/) | MIT/Apache-2.0 | LICENSE-APACHE #769f80b5bcb42ed0, LICENSE-MIT #8569ebf6bf52937b |
| [core_maths 0.1.1](https://docs.rs/crate/core_maths/0.1.1/source/) | MIT | LICENSE #9ebf8c4cc0b735ca |
| [coreaudio-rs 0.14.2](https://docs.rs/crate/coreaudio-rs/0.14.2/source/) | MIT/Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #7576269ea71f767b |
| [cosmic-text 0.19.0](https://docs.rs/crate/cosmic-text/0.19.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #000b4962e6b27176, LICENSE-MIT #95557bafe728379e |
| [cpal 0.18.2](https://docs.rs/crate/cpal/0.18.2/source/) | Apache-2.0 | LICENSE #c71d239df91726fc |
| [cpufeatures 0.2.17](https://docs.rs/crate/cpufeatures/0.2.17/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a9040321c3712d8f, LICENSE-MIT #ae9baa7beea91027 |
| [cpufeatures 0.3.2](https://docs.rs/crate/cpufeatures/0.3.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a9040321c3712d8f, LICENSE-MIT #73b9dc2e79c73089 |
| [crc32fast 1.5.6](https://docs.rs/crate/crc32fast/1.5.6/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #61d383b05b87d78f |
| [crossbeam-utils 0.8.23](https://docs.rs/crate/crossbeam-utils/0.8.23/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #5734ed989dfca1f6 |
| [crunchy 0.2.4](https://docs.rs/crate/crunchy/0.2.4/source/) | MIT | LICENSE #3eab77734a181b2a |
| [crypto-common 0.1.7](https://docs.rs/crate/crypto-common/0.1.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a9040321c3712d8f, LICENSE-MIT #3521672491a34794 |
| [cursor-icon 1.2.0](https://docs.rs/crate/cursor-icon/1.2.0/source/) | MIT OR Apache-2.0 OR Zlib | LICENSE-APACHE #b59affd015e517ed, LICENSE-MIT #c138726a726ac37b, LICENSE-ZLIB #01e533bd94e8f1c3 |
| [dasp_sample 0.11.0](https://docs.rs/crate/dasp_sample/0.11.0/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [data-encoding 2.11.1](https://docs.rs/crate/data-encoding/2.11.1/source/) | MIT | LICENSE #b68ad1a3367b8254 |
| [digest 0.10.7](https://docs.rs/crate/digest/0.10.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a9040321c3712d8f, LICENSE-MIT #9e0dfd2dd4173a53 |
| [dispatch 0.2.0](https://docs.rs/crate/dispatch/0.2.0/source/) | MIT | Review source headers and upstream notices |
| [dispatch2 0.3.1](https://docs.rs/crate/dispatch2/0.3.1/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [displaydoc 0.2.7](https://docs.rs/crate/displaydoc/0.2.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [dlib 0.5.3](https://docs.rs/crate/dlib/0.5.3/source/) | MIT | LICENSE.txt #10e5daea68c3ab7d |
| [document-features 0.2.12](https://docs.rs/crate/document-features/0.2.12/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #074e6e32c86a4c0e, LICENSE-MIT #aa893340d14b9844 |
| [downcast-rs 1.2.1](https://docs.rs/crate/downcast-rs/1.2.1/source/) | MIT/Apache-2.0 | LICENSE-APACHE #8173d5c29b4f956d, LICENSE-MIT #fb252fecf98d9af8 |
| [dpi 0.1.2](https://docs.rs/crate/dpi/0.1.2/source/) | Apache-2.0 AND MIT | LICENSE #6dc0e068dcf3a5bc, LICENSE-LIBM-MIT #9eff396a99bafd20 |
| [either 1.19.0](https://docs.rs/crate/either/1.19.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #7576269ea71f767b |
| [encoding_rs 0.8.44](https://docs.rs/crate/encoding_rs/0.8.44/source/) | (Apache-2.0 OR MIT) AND BSD-3-Clause | COPYRIGHT #11789f45bb180841, LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #3fa4ca83dcc92378, LICENSE-WHATWG #838118388fe5c2e7 |
| [endi 1.1.1](https://docs.rs/crate/endi/1.1.1/source/) | MIT | LICENSE-MIT #23f18e03dc49df91 |
| [enum-primitive-derive 0.3.0](https://docs.rs/crate/enum-primitive-derive/0.3.0/source/) | MIT | LICENSE #819e0555b2950792 |
| [enumflags2 0.7.12](https://docs.rs/crate/enumflags2/0.7.12/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #41ba8a366e4129d0, LICENSE-MIT #2e3edd2716fb1561 |
| [enumflags2_derive 0.7.12](https://docs.rs/crate/enumflags2_derive/0.7.12/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #68d7c3ae5b131ec5, LICENSE-MIT #d13669f0eaff9b70 |
| [equivalent 1.0.3](https://docs.rs/crate/equivalent/1.0.3/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #7365cc8878a1d7ce |
| [errno 0.3.15](https://docs.rs/crate/errno/0.3.15/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #8764a597675778dd |
| [error-code 3.4.0](https://docs.rs/crate/error-code/3.4.0/source/) | BSL-1.0 | LICENSE #c9bff75738922193 |
| [event-listener 5.4.2](https://docs.rs/crate/event-listener/5.4.2/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [event-listener-strategy 0.5.4](https://docs.rs/crate/event-listener-strategy/0.5.4/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [extended 0.1.0](https://docs.rs/crate/extended/0.1.0/source/) | MIT | LICENSE.txt #25a0874d15e7c834 |
| [fastrand 2.5.0](https://docs.rs/crate/fastrand/2.5.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [fdeflate 0.3.7](https://docs.rs/crate/fdeflate/0.3.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #0d542e0c8804e39a, LICENSE-MIT #c77a4cf9da729987 |
| [find-msvc-tools 0.1.18](https://docs.rs/crate/find-msvc-tools/0.1.18/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [fixedbitset 0.5.9](https://docs.rs/crate/fixedbitset/0.5.9/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #ce592787ff2321fe |
| [flate2 1.1.11](https://docs.rs/crate/flate2/1.1.11/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #025436edff4cfcdd |
| [fnv 1.0.7](https://docs.rs/crate/fnv/1.0.7/source/) | Apache-2.0 / MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #65fdb6c76cd61612 |
| [foldhash 0.1.5](https://docs.rs/crate/foldhash/0.1.5/source/) | Zlib | LICENSE #b1181a40b2a7b25c |
| [foldhash 0.2.0](https://docs.rs/crate/foldhash/0.2.0/source/) | Zlib | LICENSE #b1181a40b2a7b25c |
| [font-types 0.11.3](https://docs.rs/crate/font-types/0.11.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a14f7d685a79c0f4, LICENSE-MIT #8a62fa27ffdccc3d |
| [font-types 0.12.7](https://docs.rs/crate/font-types/0.12.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #eba684204073ed71, LICENSE-MIT #7b4c9a3946dfcea7 |
| [fontconfig-parser 0.5.9](https://docs.rs/crate/fontconfig-parser/0.5.9/source/) | MIT | LICENSE #f421b8e542226295 |
| [fontdb 0.23.0](https://docs.rs/crate/fontdb/0.23.0/source/) | MIT | LICENSE #59a1fdac3bd55004 |
| [foreign-types 0.3.2](https://docs.rs/crate/foreign-types/0.3.2/source/) | MIT/Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #333ea3aaa3cadb81 |
| [foreign-types 0.5.0](https://docs.rs/crate/foreign-types/0.5.0/source/) | MIT/Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #333ea3aaa3cadb81 |
| [foreign-types-macros 0.2.4](https://docs.rs/crate/foreign-types-macros/0.2.4/source/) | MIT/Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #333ea3aaa3cadb81 |
| [foreign-types-shared 0.1.1](https://docs.rs/crate/foreign-types-shared/0.1.1/source/) | MIT/Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #333ea3aaa3cadb81 |
| [foreign-types-shared 0.3.1](https://docs.rs/crate/foreign-types-shared/0.3.1/source/) | MIT/Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #333ea3aaa3cadb81 |
| [form_urlencoded 1.2.3](https://docs.rs/crate/form_urlencoded/1.2.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #20c7855c364d57ea |
| [futures 0.3.34](https://docs.rs/crate/futures/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #275c491d6d116055, LICENSE-MIT #6652c868f35dfe5e |
| [futures-channel 0.3.34](https://docs.rs/crate/futures-channel/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #275c491d6d116055, LICENSE-MIT #6652c868f35dfe5e |
| [futures-core 0.3.34](https://docs.rs/crate/futures-core/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #275c491d6d116055, LICENSE-MIT #6652c868f35dfe5e |
| [futures-executor 0.3.34](https://docs.rs/crate/futures-executor/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #275c491d6d116055, LICENSE-MIT #6652c868f35dfe5e |
| [futures-io 0.3.34](https://docs.rs/crate/futures-io/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #275c491d6d116055, LICENSE-MIT #6652c868f35dfe5e |
| [futures-lite 2.6.1](https://docs.rs/crate/futures-lite/2.6.1/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91, LICENSE-THIRD-PARTY #6226d0632e2e1a80 |
| [futures-macro 0.3.34](https://docs.rs/crate/futures-macro/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #275c491d6d116055, LICENSE-MIT #6652c868f35dfe5e |
| [futures-sink 0.3.34](https://docs.rs/crate/futures-sink/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #275c491d6d116055, LICENSE-MIT #6652c868f35dfe5e |
| [futures-task 0.3.34](https://docs.rs/crate/futures-task/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #275c491d6d116055, LICENSE-MIT #6652c868f35dfe5e |
| [futures-util 0.3.34](https://docs.rs/crate/futures-util/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #275c491d6d116055, LICENSE-MIT #6652c868f35dfe5e |
| [generic-array 0.14.7](https://docs.rs/crate/generic-array/0.14.7/source/) | MIT | LICENSE #c09aae9d3c77b531 |
| [gethostname 1.1.0](https://docs.rs/crate/gethostname/1.1.0/source/) | Apache-2.0 | LICENSE #a60eea8175145316 |
| [getrandom 0.2.17](https://docs.rs/crate/getrandom/0.2.17/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #aaff376532ea30a0, LICENSE-MIT #42fa16951ce7f24b |
| [getrandom 0.3.4](https://docs.rs/crate/getrandom/0.3.4/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #aaff376532ea30a0, LICENSE-MIT #29e9fe5074bd27e0 |
| [getrandom 0.4.4](https://docs.rs/crate/getrandom/0.4.4/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #aaff376532ea30a0, LICENSE-MIT #523a42c25d245dde |
| [gpu-allocator 0.28.0](https://docs.rs/crate/gpu-allocator/0.28.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #0178e21322b0e88a, LICENSE-MIT #ad41be6cc6538b29 |
| [h2 0.4.21](https://docs.rs/crate/h2/0.4.21/source/) | MIT | LICENSE #b21623012e6c453d |
| [half 2.7.1](https://docs.rs/crate/half/2.7.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a6cba85bc92e0cff, LICENSE-MIT #508a77d2e7b51d98 |
| [harfrust 0.5.2](https://docs.rs/crate/harfrust/0.5.2/source/) | MIT | Review source headers and upstream notices |
| [hashbrown 0.15.5](https://docs.rs/crate/hashbrown/0.15.5/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #ff8f68cb076caf8c |
| [hashbrown 0.16.1](https://docs.rs/crate/hashbrown/0.16.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #ff8f68cb076caf8c |
| [hashbrown 0.17.2](https://docs.rs/crate/hashbrown/0.17.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #ff8f68cb076caf8c |
| [hermit-abi 0.5.3](https://docs.rs/crate/hermit-abi/0.5.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [hex 0.4.3](https://docs.rs/crate/hex/0.4.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #f7bdb3426d045cd5 |
| [home 0.5.12](https://docs.rs/crate/home/0.5.12/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #8ada45cd9f843acf, LICENSE-MIT #23f18e03dc49df91 |
| [http 1.6.0](https://docs.rs/crate/http/1.6.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #8bb1b50b0e5c9399, LICENSE-MIT #dc91f8200e4b2a1f |
| [http-body 1.1.0](https://docs.rs/crate/http-body/1.1.0/source/) | MIT | LICENSE #248378d0a3383c17 |
| [http-body-util 0.1.5](https://docs.rs/crate/http-body-util/0.1.5/source/) | MIT | LICENSE #248378d0a3383c17 |
| [httparse 1.10.1](https://docs.rs/crate/httparse/1.10.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #391a5396cec6230b |
| [hyper 1.13.1](https://docs.rs/crate/hyper/1.13.1/source/) | MIT | LICENSE #2d01890414494742 |
| [hyper-rustls 0.27.11](https://docs.rs/crate/hyper-rustls/0.27.11/source/) | Apache-2.0 OR ISC OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-ISC #7cfafc877eccc46c, LICENSE-MIT #709e3175b4212f7b |
| [hyper-tls 0.6.0](https://docs.rs/crate/hyper-tls/0.6.0/source/) | MIT/Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #7b033f57f23fffca |
| [hyper-util 0.1.22](https://docs.rs/crate/hyper-util/0.1.22/source/) | MIT | LICENSE #9e0a97848ea543ae |
| [icu_collections 2.4.0](https://docs.rs/crate/icu_collections/2.4.0/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [icu_locale_core 2.4.0](https://docs.rs/crate/icu_locale_core/2.4.0/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [icu_normalizer 2.4.0](https://docs.rs/crate/icu_normalizer/2.4.0/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [icu_normalizer_data 2.4.0](https://docs.rs/crate/icu_normalizer_data/2.4.0/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [icu_properties 2.4.0](https://docs.rs/crate/icu_properties/2.4.0/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [icu_properties_data 2.4.0](https://docs.rs/crate/icu_properties_data/2.4.0/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [icu_provider 2.4.0](https://docs.rs/crate/icu_provider/2.4.0/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [idna 1.1.0](https://docs.rs/crate/idna/1.1.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #b38f11f6096706e6 |
| [idna_adapter 1.2.2](https://docs.rs/crate/idna_adapter/1.2.2/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #8b43ce8accd61e9d |
| [image 0.25.10](https://docs.rs/crate/image/0.25.10/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #0d542e0c8804e39a, LICENSE-MIT #c77a4cf9da729987 |
| [image-webp 0.2.5](https://docs.rs/crate/image-webp/0.2.5/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #0d542e0c8804e39a, LICENSE-MIT #c77a4cf9da729987 |
| [indexmap 2.15.0](https://docs.rs/crate/indexmap/2.15.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #ecc269ef87fd38a1 |
| [ipnet 2.12.3](https://docs.rs/crate/ipnet/2.12.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #87d9feb9238c6bd8, LICENSE-MIT #47dc9ff29128ddfb |
| [itoa 1.0.19](https://docs.rs/crate/itoa/1.0.19/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [jni 0.22.5](https://docs.rs/crate/jni/0.22.5/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [jni-macros 0.22.5](https://docs.rs/crate/jni-macros/0.22.5/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [jni-sys 0.3.1](https://docs.rs/crate/jni-sys/0.3.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #1d85bd754b04ceec |
| [jni-sys 0.4.1](https://docs.rs/crate/jni-sys/0.4.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #1d85bd754b04ceec |
| [jni-sys-macros 0.4.1](https://docs.rs/crate/jni-sys-macros/0.4.1/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [jobserver 0.1.36](https://docs.rs/crate/jobserver/0.1.36/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [js-sys 0.3.107](https://docs.rs/crate/js-sys/0.3.107/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [lazy_static 1.5.1](https://docs.rs/crate/lazy_static/1.5.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [lewton 0.10.2](https://docs.rs/crate/lewton/0.10.2/source/) | MIT OR Apache-2.0 | LICENSE #9e32628a9d574751 |
| [libc 0.2.191](https://docs.rs/crate/libc/0.2.191/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #123a331b5dbf04c3 |
| [libloading 0.8.9](https://docs.rs/crate/libloading/0.8.9/source/) | ISC | LICENSE #b29f8b01452350c2 |
| [libm 0.2.16](https://docs.rs/crate/libm/0.2.16/source/) | MIT | LICENSE.txt #3823dda7cf046602 |
| [libredox 0.1.25](https://docs.rs/crate/libredox/0.1.25/source/) | MIT | LICENSE #8d073a6a80d1ef2d |
| [linebender_resource_handle 0.1.1](https://docs.rs/crate/linebender_resource_handle/0.1.1/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a6cba85bc92e0cff, LICENSE-MIT #508a77d2e7b51d98 |
| [linux-raw-sys 0.12.1](https://docs.rs/crate/linux-raw-sys/0.12.1/source/) | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | COPYRIGHT #3290ae0fbc9ddb77, LICENSE-APACHE #a60eea8175145316, LICENSE-Apache-2.0_WITH_LLVM-exception #268872b9816f90fd, LICENSE-MIT #23f18e03dc49df91 |
| [linux-raw-sys 0.4.15](https://docs.rs/crate/linux-raw-sys/0.4.15/source/) | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | COPYRIGHT #3290ae0fbc9ddb77, LICENSE-APACHE #a60eea8175145316, LICENSE-Apache-2.0_WITH_LLVM-exception #268872b9816f90fd, LICENSE-MIT #23f18e03dc49df91 |
| [litemap 0.8.3](https://docs.rs/crate/litemap/0.8.3/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [litrs 1.1.0](https://docs.rs/crate/litrs/1.1.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #7dc1552e88f49132 |
| [lock_api 0.4.14](https://docs.rs/crate/lock_api/0.4.14/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #c9a75f18b9ab2927 |
| [log 0.4.35](https://docs.rs/crate/log/0.4.35/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #6485b8ed310d3f03 |
| [lru-slab 0.1.3](https://docs.rs/crate/lru-slab/0.1.3/source/) | MIT OR Apache-2.0 OR Zlib | LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #1466d9b4f3a59bb8, LICENSE-ZLIB #09785877275ffada |
| [mach2 0.6.0](https://docs.rs/crate/mach2/0.6.0/source/) | BSD-2-Clause OR MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-BSD #044983df14c97f2f, LICENSE-MIT #3f9f0f7e5a5911a8 |
| [memchr 2.8.4](https://docs.rs/crate/memchr/2.8.4/source/) | Unlicense OR MIT | COPYING #01c266bced4a434d, LICENSE-MIT #0f96a83840e146e4, UNLICENSE #7e12e5df4bae12cb |
| [memmap2 0.9.12](https://docs.rs/crate/memmap2/0.9.12/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #04ea4849dba9dcae, LICENSE-MIT #0d25d03b5ab49576 |
| [memoffset 0.9.1](https://docs.rs/crate/memoffset/0.9.1/source/) | MIT | LICENSE #3234ac55816264ee |
| [mime 0.3.18](https://docs.rs/crate/mime/0.3.18/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #df9cfd06d8a44d9a |
| [miniz_oxide 0.8.9](https://docs.rs/crate/miniz_oxide/0.8.9/source/) | MIT OR Zlib OR Apache-2.0 | LICENSE #4108245a1f2df9d4, LICENSE-APACHE.md #0d542e0c8804e39a, LICENSE-MIT.md #799e9ca9d179295e, LICENSE-ZLIB.md #0a54e647fe541046 |
| [miniz_oxide 0.9.1](https://docs.rs/crate/miniz_oxide/0.9.1/source/) | MIT OR Zlib OR Apache-2.0 | LICENSE #4108245a1f2df9d4, LICENSE-APACHE.md #0d542e0c8804e39a, LICENSE-MIT.md #799e9ca9d179295e, LICENSE-ZLIB.md #0a54e647fe541046 |
| [mio 1.2.6](https://docs.rs/crate/mio/1.2.6/source/) | MIT | LICENSE #07919255c7e04793 |
| [moxcms 0.8.2](https://docs.rs/crate/moxcms/0.8.2/source/) | BSD-3-Clause OR Apache-2.0 | LICENSE-APACHE.md #90bf2d659c430451, LICENSE.md #2aa92cada6431e75 |
| [multiversion_no_op 1.0.0](https://docs.rs/crate/multiversion_no_op/1.0.0/source/) | Apache-2.0 OR MIT | COPYRIGHT #d2a809eafabba137, LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #3fa4ca83dcc92378 |
| [naga 30.0.2](https://docs.rs/crate/naga/30.0.2/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #dc0d97139e820581 |
| [naga-types 30.0.2](https://docs.rs/crate/naga-types/30.0.2/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #dc0d97139e820581 |
| [native-tls 0.2.18](https://docs.rs/crate/native-tls/0.2.18/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #f2ad7982ddbfa8c4 |
| [ndk 0.9.0](https://docs.rs/crate/ndk/0.9.0/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [ndk-context 0.1.1](https://docs.rs/crate/ndk-context/0.1.1/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [ndk-sys 0.6.0+11769913](https://docs.rs/crate/ndk-sys/0.6.0+11769913/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [nom 8.0.0](https://docs.rs/crate/nom/8.0.0/source/) | MIT | LICENSE #4dbda04344456f09 |
| [num-derive 0.4.2](https://docs.rs/crate/num-derive/0.4.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #6485b8ed310d3f03 |
| [num-traits 0.2.19](https://docs.rs/crate/num-traits/0.2.19/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #6485b8ed310d3f03 |
| [num_enum 0.7.6](https://docs.rs/crate/num_enum/0.7.6/source/) | BSD-3-Clause OR MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-BSD #0be96d891d00e0ae, LICENSE-MIT #23f18e03dc49df91 |
| [num_enum_derive 0.7.6](https://docs.rs/crate/num_enum_derive/0.7.6/source/) | BSD-3-Clause OR MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-BSD #0be96d891d00e0ae, LICENSE-MIT #23f18e03dc49df91 |
| [objc-sys 0.3.5](https://docs.rs/crate/objc-sys/0.3.5/source/) | MIT | Review source headers and upstream notices |
| [objc2 0.5.3](https://docs.rs/crate/objc2/0.5.3/source/) | MIT | Review source headers and upstream notices |
| [objc2 0.6.5](https://docs.rs/crate/objc2/0.6.5/source/) | MIT | Review source headers and upstream notices |
| [objc2-app-kit 0.2.2](https://docs.rs/crate/objc2-app-kit/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-app-kit 0.3.2](https://docs.rs/crate/objc2-app-kit/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-audio-toolbox 0.3.2](https://docs.rs/crate/objc2-audio-toolbox/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-av-foundation 0.3.2](https://docs.rs/crate/objc2-av-foundation/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-avf-audio 0.3.2](https://docs.rs/crate/objc2-avf-audio/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-cloud-kit 0.2.2](https://docs.rs/crate/objc2-cloud-kit/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-contacts 0.2.2](https://docs.rs/crate/objc2-contacts/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-core-audio 0.3.2](https://docs.rs/crate/objc2-core-audio/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-core-audio-types 0.3.2](https://docs.rs/crate/objc2-core-audio-types/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-core-data 0.2.2](https://docs.rs/crate/objc2-core-data/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-core-foundation 0.3.2](https://docs.rs/crate/objc2-core-foundation/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-core-graphics 0.3.2](https://docs.rs/crate/objc2-core-graphics/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-core-image 0.2.2](https://docs.rs/crate/objc2-core-image/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-core-location 0.2.2](https://docs.rs/crate/objc2-core-location/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-encode 4.1.0](https://docs.rs/crate/objc2-encode/4.1.0/source/) | MIT | Review source headers and upstream notices |
| [objc2-foundation 0.2.2](https://docs.rs/crate/objc2-foundation/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-foundation 0.3.2](https://docs.rs/crate/objc2-foundation/0.3.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-io-surface 0.3.2](https://docs.rs/crate/objc2-io-surface/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-link-presentation 0.2.2](https://docs.rs/crate/objc2-link-presentation/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-media-player 0.3.2](https://docs.rs/crate/objc2-media-player/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-metal 0.2.2](https://docs.rs/crate/objc2-metal/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-metal 0.3.2](https://docs.rs/crate/objc2-metal/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-quartz-core 0.2.2](https://docs.rs/crate/objc2-quartz-core/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-quartz-core 0.3.2](https://docs.rs/crate/objc2-quartz-core/0.3.2/source/) | Zlib OR Apache-2.0 OR MIT | Review source headers and upstream notices |
| [objc2-symbols 0.2.2](https://docs.rs/crate/objc2-symbols/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-ui-kit 0.2.2](https://docs.rs/crate/objc2-ui-kit/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-uniform-type-identifiers 0.2.2](https://docs.rs/crate/objc2-uniform-type-identifiers/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [objc2-user-notifications 0.2.2](https://docs.rs/crate/objc2-user-notifications/0.2.2/source/) | MIT | Review source headers and upstream notices |
| [ogg 0.8.0](https://docs.rs/crate/ogg/0.8.0/source/) | BSD-3-Clause | LICENSE #96635754c52c4cd1 |
| [once_cell 1.21.4](https://docs.rs/crate/once_cell/1.21.4/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [openssl 0.10.83](https://docs.rs/crate/openssl/0.10.83/source/) | Apache-2.0 | LICENSE #f3d4287b4a21c517, LICENSE-APACHE #c6596eb7be8581c1 |
| [openssl-macros 0.1.2](https://docs.rs/crate/openssl-macros/0.1.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #ea5ab440900ab271 |
| [openssl-probe 0.2.2](https://docs.rs/crate/openssl-probe/0.2.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [openssl-sys 0.9.119](https://docs.rs/crate/openssl-sys/0.9.119/source/) | MIT | LICENSE-MIT #378f5840b258e277 |
| [orbclient 0.3.55](https://docs.rs/crate/orbclient/0.3.55/source/) | MIT | LICENSE #3d3568e12e4408be |
| [ordered-float 5.5.1](https://docs.rs/crate/ordered-float/5.5.1/source/) | MIT | LICENSE-MIT #f7715d38a3fa1b4a |
| [ordered-stream 0.2.0](https://docs.rs/crate/ordered-stream/0.2.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [os_pipe 1.2.4](https://docs.rs/crate/os_pipe/1.2.4/source/) | MIT | LICENSE #8f71659370c5268d |
| [owned_ttf_parser 0.25.3](https://docs.rs/crate/owned_ttf_parser/0.25.3/source/) | Apache-2.0 | LICENSE #a6cba85bc92e0cff |
| [parking 2.2.1](https://docs.rs/crate/parking/2.2.1/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91, LICENSE-THIRD-PARTY #9a6d7a3c1b8edcc7 |
| [parking_lot 0.12.5](https://docs.rs/crate/parking_lot/0.12.5/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #c9a75f18b9ab2927 |
| [parking_lot_core 0.9.12](https://docs.rs/crate/parking_lot_core/0.9.12/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #c9a75f18b9ab2927 |
| [percent-encoding 2.3.2](https://docs.rs/crate/percent-encoding/2.3.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #b38f11f6096706e6 |
| [petgraph 0.8.3](https://docs.rs/crate/petgraph/0.8.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #7576269ea71f767b |
| [phf 0.14.0](https://docs.rs/crate/phf/0.14.0/source/) | MIT | LICENSE #0ab4d106b6faac07 |
| [phf_generator 0.14.0](https://docs.rs/crate/phf_generator/0.14.0/source/) | MIT | LICENSE #0ab4d106b6faac07 |
| [phf_macros 0.14.0](https://docs.rs/crate/phf_macros/0.14.0/source/) | MIT | LICENSE #0ab4d106b6faac07 |
| [phf_shared 0.14.0](https://docs.rs/crate/phf_shared/0.14.0/source/) | MIT | LICENSE #0ab4d106b6faac07 |
| [pin-project 1.2.0](https://docs.rs/crate/pin-project/1.2.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #0d542e0c8804e39a, LICENSE-MIT #23f18e03dc49df91 |
| [pin-project-internal 1.2.0](https://docs.rs/crate/pin-project-internal/1.2.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #0d542e0c8804e39a, LICENSE-MIT #23f18e03dc49df91 |
| [pin-project-lite 0.2.19](https://docs.rs/crate/pin-project-lite/0.2.19/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #0d542e0c8804e39a, LICENSE-MIT #23f18e03dc49df91 |
| [piper 0.2.4](https://docs.rs/crate/piper/0.2.4/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [pkg-config 0.3.34](https://docs.rs/crate/pkg-config/0.3.34/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [plain 0.2.3](https://docs.rs/crate/plain/0.2.3/source/) | MIT/Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #bc12b75fd8182981 |
| [png 0.18.1](https://docs.rs/crate/png/0.18.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #eaf40297c75da471 |
| [polling 3.12.0](https://docs.rs/crate/polling/3.12.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [pollster 1.0.3](https://docs.rs/crate/pollster/1.0.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #cc02a53316678ca2 |
| [portable-atomic 1.15.0](https://docs.rs/crate/portable-atomic/1.15.0/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #0d542e0c8804e39a, LICENSE-MIT #23f18e03dc49df91 |
| [portable-atomic-util 0.2.8](https://docs.rs/crate/portable-atomic-util/0.2.8/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #0d542e0c8804e39a, LICENSE-MIT #23f18e03dc49df91 |
| [potential_utf 0.1.6](https://docs.rs/crate/potential_utf/0.1.6/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [ppv-lite86 0.2.21](https://docs.rs/crate/ppv-lite86/0.2.21/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #0218327e7a480793, LICENSE-MIT #4cada0bd02ea3692 |
| [presser 0.3.1](https://docs.rs/crate/presser/0.3.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #8173d5c29b4f956d, LICENSE-MIT #090a294a492ab2f4 |
| [proc-macro-crate 3.5.0](https://docs.rs/crate/proc-macro-crate/3.5.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #8ada45cd9f843acf, LICENSE-MIT #23f18e03dc49df91 |
| [proc-macro2 1.0.107](https://docs.rs/crate/proc-macro2/1.0.107/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [profiling 1.0.18](https://docs.rs/crate/profiling/1.0.18/source/) | MIT OR Apache-2.0 | Review source headers and upstream notices |
| [protobuf 3.7.2](https://docs.rs/crate/protobuf/3.7.2/source/) | MIT | LICENSE.txt #7f2fa80a60e84f8d |
| [protobuf-codegen 3.7.2](https://docs.rs/crate/protobuf-codegen/3.7.2/source/) | MIT | LICENSE.txt #7f2fa80a60e84f8d |
| [protobuf-parse 3.7.2](https://docs.rs/crate/protobuf-parse/3.7.2/source/) | MIT | LICENSE.txt #ea240b0b1a772a07 |
| [protobuf-support 3.7.2](https://docs.rs/crate/protobuf-support/3.7.2/source/) | MIT | LICENSE.txt #7f2fa80a60e84f8d |
| [pulseaudio 0.3.2](https://docs.rs/crate/pulseaudio/0.3.2/source/) | MIT | LICENSE.md #fb9e808c9dd52f9d |
| [pxfm 0.2.2](https://docs.rs/crate/pxfm/0.2.2/source/) | BSD-3-Clause OR Apache-2.0 | LICENSE-APACHE.md #90bf2d659c430451, LICENSE.md #2aa92cada6431e75 |
| [quick-error 2.0.1](https://docs.rs/crate/quick-error/2.0.1/source/) | MIT/Apache-2.0 | LICENSE-APACHE #c6596eb7be8581c1, LICENSE-MIT #058f01fe181608d0 |
| [quick-xml 0.41.0](https://docs.rs/crate/quick-xml/0.41.0/source/) | MIT | LICENSE-MIT.md #5b2c207dcf571267 |
| [quinn 0.11.12](https://docs.rs/crate/quinn/0.11.12/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c71d239df91726fc, LICENSE-MIT #4b2d0aca6789fa39 |
| [quinn-proto 0.11.19](https://docs.rs/crate/quinn-proto/0.11.19/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c71d239df91726fc, LICENSE-MIT #4b2d0aca6789fa39 |
| [quinn-udp 0.5.16](https://docs.rs/crate/quinn-udp/0.5.16/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c71d239df91726fc, LICENSE-MIT #4b2d0aca6789fa39 |
| [quote 1.0.47](https://docs.rs/crate/quote/1.0.47/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [r-efi 5.3.0](https://docs.rs/crate/r-efi/5.3.0/source/) | MIT OR Apache-2.0 OR LGPL-2.1-or-later | Review source headers and upstream notices |
| [r-efi 7.2.0](https://docs.rs/crate/r-efi/7.2.0/source/) | MIT OR Apache-2.0 OR LGPL-2.1-or-later | Review source headers and upstream notices |
| [rand 0.10.5](https://docs.rs/crate/rand/0.10.5/source/) | MIT OR Apache-2.0 | COPYRIGHT #b45e2cf53cd85e1c, LICENSE-APACHE #35242e7a83f69875, LICENSE-MIT #209fbbe0ad52d923 |
| [rand 0.9.5](https://docs.rs/crate/rand/0.9.5/source/) | MIT OR Apache-2.0 | COPYRIGHT #90eb64f0279b0d94, LICENSE-APACHE #35242e7a83f69875, LICENSE-MIT #209fbbe0ad52d923 |
| [rand_chacha 0.9.0](https://docs.rs/crate/rand_chacha/0.9.0/source/) | MIT OR Apache-2.0 | COPYRIGHT #90eb64f0279b0d94, LICENSE-APACHE #35242e7a83f69875, LICENSE-MIT #209fbbe0ad52d923 |
| [rand_core 0.10.1](https://docs.rs/crate/rand_core/0.10.1/source/) | MIT OR Apache-2.0 | COPYRIGHT #92b81db30f7ab6d6, LICENSE-APACHE #6df43f6f4b5d4587, LICENSE-MIT #8b6e9feec03e7c9a |
| [rand_core 0.9.5](https://docs.rs/crate/rand_core/0.9.5/source/) | MIT OR Apache-2.0 | COPYRIGHT #90eb64f0279b0d94, LICENSE-APACHE #6df43f6f4b5d4587, LICENSE-MIT #209fbbe0ad52d923 |
| [rand_pcg 0.10.3](https://docs.rs/crate/rand_pcg/0.10.3/source/) | MIT OR Apache-2.0 | COPYRIGHT #90eb64f0279b0d94, LICENSE-APACHE #6df43f6f4b5d4587, LICENSE-MIT #2234e3cefee876ae |
| [range-alloc 0.1.5](https://docs.rs/crate/range-alloc/0.1.5/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #ba00052102ed8794 |
| [rangemap 1.10.0](https://docs.rs/crate/rangemap/1.10.0/source/) | MIT/Apache-2.0 | LICENSE-APACHE #1c7745cc26c7294b, LICENSE-MIT #29a4c3823ee29ee5 |
| [raw-window-handle 0.6.2](https://docs.rs/crate/raw-window-handle/0.6.2/source/) | MIT OR Apache-2.0 OR Zlib | LICENSE-APACHE.md #0d542e0c8804e39a, LICENSE-MIT.md #9c5a80639a57c1c9, LICENSE-ZLIB.md #ae895c8576e682f3 |
| [raw-window-metal 1.1.0](https://docs.rs/crate/raw-window-metal/1.1.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #f9c4c77baa382800 |
| [read-fonts 0.37.0](https://docs.rs/crate/read-fonts/0.37.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a14f7d685a79c0f4, LICENSE-MIT #8a62fa27ffdccc3d |
| [read-fonts 0.47.0](https://docs.rs/crate/read-fonts/0.47.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #eba684204073ed71, LICENSE-MIT #7b4c9a3946dfcea7 |
| [redox_syscall 0.4.1](https://docs.rs/crate/redox_syscall/0.4.1/source/) | MIT | LICENSE #efcfee7981ff7243 |
| [redox_syscall 0.5.18](https://docs.rs/crate/redox_syscall/0.5.18/source/) | MIT | LICENSE #efcfee7981ff7243 |
| [redox_syscall 0.9.5](https://docs.rs/crate/redox_syscall/0.9.5/source/) | MIT | LICENSE #efcfee7981ff7243 |
| [regex 1.13.2](https://docs.rs/crate/regex/1.13.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #6485b8ed310d3f03 |
| [regex-automata 0.4.19](https://docs.rs/crate/regex-automata/0.4.19/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #6485b8ed310d3f03 |
| [regex-syntax 0.8.12](https://docs.rs/crate/regex-syntax/0.8.12/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #6485b8ed310d3f03 |
| [renderdoc-sys 1.1.0](https://docs.rs/crate/renderdoc-sys/1.1.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #24b2f2eff5a7622e |
| [reqwest 0.12.28](https://docs.rs/crate/reqwest/0.12.28/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #751963a8b88c0e3a, LICENSE-MIT #47d4e1803702728e |
| [ring 0.17.14](https://docs.rs/crate/ring/0.17.14/source/) | Apache-2.0 AND ISC | LICENSE #b3d734001a94efff, LICENSE-BoringSSL #005fc765ddc5115d, LICENSE-other-bits #f025ccfb7dfb6bdf |
| [roxmltree 0.21.3](https://docs.rs/crate/roxmltree/0.21.3/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #fffe218c1e349e1d |
| [rust_h264 0.6.1](https://docs.rs/crate/rust_h264/0.6.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #f96425ecb67b7cce, LICENSE-MIT #d587ec46ffb8dc00 |
| [rustc-hash 1.1.0](https://docs.rs/crate/rustc-hash/1.1.0/source/) | Apache-2.0/MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [rustc-hash 2.1.5](https://docs.rs/crate/rustc-hash/2.1.5/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #95bd3988beee069f, LICENSE-MIT #30fefc3a7d6a0041 |
| [rustc_version 0.4.1](https://docs.rs/crate/rustc_version/0.4.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #c9a75f18b9ab2927 |
| [rustix 0.38.44](https://docs.rs/crate/rustix/0.38.44/source/) | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | COPYRIGHT #377c2e7c53250cc5, LICENSE-APACHE #a60eea8175145316, LICENSE-Apache-2.0_WITH_LLVM-exception #268872b9816f90fd, LICENSE-MIT #23f18e03dc49df91 |
| [rustix 1.1.6](https://docs.rs/crate/rustix/1.1.6/source/) | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | COPYRIGHT #377c2e7c53250cc5, LICENSE-APACHE #a60eea8175145316, LICENSE-Apache-2.0_WITH_LLVM-exception #268872b9816f90fd, LICENSE-MIT #23f18e03dc49df91 |
| [rustls 0.23.49](https://docs.rs/crate/rustls/0.23.49/source/) | Apache-2.0 OR ISC OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-ISC #7cfafc877eccc46c, LICENSE-MIT #709e3175b4212f7b |
| [rustls-pki-types 1.16.0](https://docs.rs/crate/rustls-pki-types/1.16.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #45fd05c4865e7c35, LICENSE-MIT #9117d922e6671255 |
| [rustls-webpki 0.103.17](https://docs.rs/crate/rustls-webpki/0.103.17/source/) | ISC | LICENSE #5b698ca13897be3a |
| [rustversion 1.0.23](https://docs.rs/crate/rustversion/1.0.23/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [ryu 1.0.23](https://docs.rs/crate/ryu/1.0.23/source/) | Apache-2.0 OR BSL-1.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-BOOST #c9bff75738922193 |
| [schannel 0.1.31](https://docs.rs/crate/schannel/0.1.31/source/) | MIT | LICENSE.md #18f1de59396251e7 |
| [scoped-tls 1.0.1](https://docs.rs/crate/scoped-tls/1.0.1/source/) | MIT/Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [scopeguard 1.2.0](https://docs.rs/crate/scopeguard/1.2.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #fb77f0a9c53e473a |
| [sctk-adwaita 0.10.1](https://docs.rs/crate/sctk-adwaita/0.10.1/source/) | MIT | LICENSE #65fc947f4bac882a |
| [security-framework 3.7.0](https://docs.rs/crate/security-framework/3.7.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #91e934255ba3b2f2 |
| [security-framework-sys 2.17.0](https://docs.rs/crate/security-framework-sys/2.17.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #91e934255ba3b2f2 |
| [self_cell 1.3.0](https://docs.rs/crate/self_cell/1.3.0/source/) | Apache-2.0 OR GPL-2.0-only | LICENSE-APACHE #c71d239df91726fc, LICENSE-GPLv2 #f9c375a1be4a41f7 |
| [semver 1.0.28](https://docs.rs/crate/semver/1.0.28/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [serde 1.0.230](https://docs.rs/crate/serde/1.0.230/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [serde_core 1.0.230](https://docs.rs/crate/serde_core/1.0.230/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [serde_derive 1.0.230](https://docs.rs/crate/serde_derive/1.0.230/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [serde_json 1.0.157](https://docs.rs/crate/serde_json/1.0.157/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [serde_repr 0.1.21](https://docs.rs/crate/serde_repr/0.1.21/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [serde_urlencoded 0.7.1](https://docs.rs/crate/serde_urlencoded/0.7.1/source/) | MIT/Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #b9eb266294324f67 |
| [sha1 0.10.7](https://docs.rs/crate/sha1/0.10.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a9040321c3712d8f, LICENSE-MIT #b4eb00df6e2a4d22 |
| [shlex 2.0.1](https://docs.rs/crate/shlex/2.0.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #553fffcd9b1cb158, LICENSE-MIT #4455bf75a9115410 |
| [signal-hook-registry 1.4.9](https://docs.rs/crate/signal-hook-registry/1.4.9/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #503558bfefe66ca1 |
| [simd-adler32 0.3.10](https://docs.rs/crate/simd-adler32/0.3.10/source/) | MIT | LICENSE.md #42a35170233e83e1 |
| [simd_cesu8 1.2.1](https://docs.rs/crate/simd_cesu8/1.2.1/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [simdutf8 0.1.5](https://docs.rs/crate/simdutf8/0.1.5/source/) | MIT OR Apache-2.0 | LICENSE-Apache #0cec06e0e55fbc3d, LICENSE-MIT #1847e0e0698142ed |
| [siphasher 1.0.4](https://docs.rs/crate/siphasher/1.0.4/source/) | MIT OR Apache-2.0 | COPYING #c962ee4d1d05ddc1, LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #f9c4c77baa382800 |
| [skrifa 0.40.0](https://docs.rs/crate/skrifa/0.40.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a14f7d685a79c0f4, LICENSE-MIT #8a62fa27ffdccc3d |
| [skrifa 0.50.0](https://docs.rs/crate/skrifa/0.50.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #eba684204073ed71, LICENSE-MIT #7b4c9a3946dfcea7 |
| [slab 0.4.12](https://docs.rs/crate/slab/0.4.12/source/) | MIT | LICENSE #8ce0830173fdac60 |
| [slotmap 1.1.1](https://docs.rs/crate/slotmap/1.1.1/source/) | Zlib | LICENSE #6cec81441b2ab2b5 |
| [smallvec 1.16.7](https://docs.rs/crate/smallvec/1.16.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #0b28172679e0009b |
| [smithay-client-toolkit 0.19.2](https://docs.rs/crate/smithay-client-toolkit/0.19.2/source/) | MIT | LICENSE.txt #13c0147abe1c7607 |
| [smithay-clipboard 0.7.2](https://docs.rs/crate/smithay-clipboard/0.7.2/source/) | MIT | LICENSE #21c2bc064d4ad1bb |
| [smol_str 0.2.2](https://docs.rs/crate/smol_str/0.2.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [smol_str 0.3.7](https://docs.rs/crate/smol_str/0.3.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #23f18e03dc49df91 |
| [socket2 0.6.7](https://docs.rs/crate/socket2/0.6.7/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [spirv 0.4.0+sdk-1.4.341.0](https://docs.rs/crate/spirv/0.4.0+sdk-1.4.341.0/source/) | Apache-2.0 | Review source headers and upstream notices |
| [stable_deref_trait 1.2.1](https://docs.rs/crate/stable_deref_trait/1.2.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #5e05b024f653a5ce |
| [static_assertions 1.1.0](https://docs.rs/crate/static_assertions/1.1.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #ea084a2373ebc1f0 |
| [strict-num 0.1.1](https://docs.rs/crate/strict-num/0.1.1/source/) | MIT | LICENSE #3085885678bb161f |
| [subtle 2.6.1](https://docs.rs/crate/subtle/2.6.1/source/) | BSD-3-Clause | LICENSE #d1fc1bc0d155df60 |
| [swash 0.2.11](https://docs.rs/crate/swash/0.2.11/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #122dadfc2eb4de0f |
| [symphonia 0.5.5](https://docs.rs/crate/symphonia/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-bundle-flac 0.5.5](https://docs.rs/crate/symphonia-bundle-flac/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-bundle-mp3 0.5.5](https://docs.rs/crate/symphonia-bundle-mp3/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-codec-aac 0.5.5](https://docs.rs/crate/symphonia-codec-aac/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-codec-pcm 0.5.5](https://docs.rs/crate/symphonia-codec-pcm/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-core 0.5.5](https://docs.rs/crate/symphonia-core/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-format-isomp4 0.5.5](https://docs.rs/crate/symphonia-format-isomp4/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-format-ogg 0.5.5](https://docs.rs/crate/symphonia-format-ogg/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-format-riff 0.5.5](https://docs.rs/crate/symphonia-format-riff/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-metadata 0.5.5](https://docs.rs/crate/symphonia-metadata/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [symphonia-utils-xiph 0.5.5](https://docs.rs/crate/symphonia-utils-xiph/0.5.5/source/) | MPL-2.0 | Review source headers and upstream notices |
| [syn 2.0.119](https://docs.rs/crate/syn/2.0.119/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [syn 3.0.10](https://docs.rs/crate/syn/3.0.10/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [sync_wrapper 1.0.3](https://docs.rs/crate/sync_wrapper/1.0.3/source/) | Apache-2.0 | LICENSE #0d542e0c8804e39a |
| [synstructure 0.14.0](https://docs.rs/crate/synstructure/0.14.0/source/) | MIT | LICENSE #219920e865eee70b |
| [sys-locale 0.3.2](https://docs.rs/crate/sys-locale/0.3.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #c71d239df91726fc, LICENSE-MIT #5cc390ab5e5e6507 |
| [system-configuration 0.8.0](https://docs.rs/crate/system-configuration/0.8.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #000cbb5bea6f2182 |
| [system-configuration-sys 0.6.0](https://docs.rs/crate/system-configuration-sys/0.6.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #000cbb5bea6f2182 |
| [tempfile 3.27.0](https://docs.rs/crate/tempfile/3.27.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #8b427f5bc5017645 |
| [thiserror 1.0.69](https://docs.rs/crate/thiserror/1.0.69/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [thiserror 2.0.21](https://docs.rs/crate/thiserror/2.0.21/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [thiserror-impl 1.0.69](https://docs.rs/crate/thiserror-impl/1.0.69/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [thiserror-impl 2.0.21](https://docs.rs/crate/thiserror-impl/2.0.21/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [tiny-skia 0.11.4](https://docs.rs/crate/tiny-skia/0.11.4/source/) | BSD-3-Clause | LICENSE #6d41e05f1d54fe72 |
| [tiny-skia-path 0.11.4](https://docs.rs/crate/tiny-skia-path/0.11.4/source/) | BSD-3-Clause | LICENSE #6d41e05f1d54fe72 |
| [tinystr 0.8.5](https://docs.rs/crate/tinystr/0.8.5/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [tinyvec 1.13.3](https://docs.rs/crate/tinyvec/1.13.3/source/) | Zlib OR Apache-2.0 OR MIT | LICENSE-APACHE.md #cfc7749b96f63bd3, LICENSE-MIT.md #fd80a26fbb3f644a, LICENSE-ZLIB.md #84b34dd7608f7fb9 |
| [tokio 1.54.2](https://docs.rs/crate/tokio/1.54.2/source/) | MIT | LICENSE #253cd04c6714889d |
| [tokio-macros 2.7.2](https://docs.rs/crate/tokio-macros/2.7.2/source/) | MIT | LICENSE #0b83dc40cba89b99 |
| [tokio-native-tls 0.3.1](https://docs.rs/crate/tokio-native-tls/0.3.1/source/) | MIT | LICENSE #898b1ae9821e98da |
| [tokio-rustls 0.26.6](https://docs.rs/crate/tokio-rustls/0.26.6/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #cc117d90b498b32b, LICENSE-MIT #e20fa2b8e0a2565f |
| [tokio-tungstenite 0.28.0](https://docs.rs/crate/tokio-tungstenite/0.28.0/source/) | MIT | LICENSE #fdd55e2b2da854b0 |
| [tokio-util 0.7.20](https://docs.rs/crate/tokio-util/0.7.20/source/) | MIT | LICENSE #253cd04c6714889d |
| [toml_datetime 1.1.3+spec-1.1.0](https://docs.rs/crate/toml_datetime/1.1.3+spec-1.1.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #249fdb6694467dd6, LICENSE-MIT #6efb0476a1cc0850 |
| [toml_edit 0.25.22+spec-1.1.0](https://docs.rs/crate/toml_edit/0.25.22+spec-1.1.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #249fdb6694467dd6, LICENSE-MIT #6efb0476a1cc0850 |
| [toml_parser 1.1.7+spec-1.1.0](https://docs.rs/crate/toml_parser/1.1.7+spec-1.1.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #249fdb6694467dd6, LICENSE-MIT #6efb0476a1cc0850 |
| [tower 0.5.3](https://docs.rs/crate/tower/0.5.3/source/) | MIT | LICENSE #4249c8e6c5ebb85f |
| [tower-http 0.6.11](https://docs.rs/crate/tower-http/0.6.11/source/) | MIT | LICENSE #5049cf464977eff4 |
| [tower-layer 0.3.3](https://docs.rs/crate/tower-layer/0.3.3/source/) | MIT | LICENSE #4249c8e6c5ebb85f |
| [tower-service 0.3.3](https://docs.rs/crate/tower-service/0.3.3/source/) | MIT | LICENSE #4249c8e6c5ebb85f |
| [tracing 0.1.45](https://docs.rs/crate/tracing/0.1.45/source/) | MIT | LICENSE #898b1ae9821e98da |
| [tracing-attributes 0.1.32](https://docs.rs/crate/tracing-attributes/0.1.32/source/) | MIT | LICENSE #898b1ae9821e98da |
| [tracing-core 0.1.37](https://docs.rs/crate/tracing-core/0.1.37/source/) | MIT | LICENSE #898b1ae9821e98da |
| [tree_magic_mini 3.2.2](https://docs.rs/crate/tree_magic_mini/3.2.2/source/) | MIT | LICENSE #a7cea8a5a56ba029 |
| [try-lock 0.2.5](https://docs.rs/crate/try-lock/0.2.5/source/) | MIT | LICENSE #c816a0749cdc6bf0 |
| [ttf-parser 0.25.1](https://docs.rs/crate/ttf-parser/0.25.1/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #f3c9fe731c701ed7 |
| [tungstenite 0.28.0](https://docs.rs/crate/tungstenite/0.28.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #7fea0ee51a4ca5d5 |
| [typenum 1.20.1](https://docs.rs/crate/typenum/1.20.1/source/) | MIT OR Apache-2.0 | LICENSE #db11fec9946737df, LICENSE-APACHE #516b24e051bf5630, LICENSE-MIT #a825bd853ab71619 |
| [uds_windows 1.2.1](https://docs.rs/crate/uds_windows/1.2.1/source/) | MIT | LICENSE #27ebda9d51f0a56b |
| [unicode-bidi 0.3.18](https://docs.rs/crate/unicode-bidi/0.3.18/source/) | MIT OR Apache-2.0 | COPYRIGHT #edb20b474f6cbd4f, LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #7b63ecd5f1902af1 |
| [unicode-ident 1.0.27](https://docs.rs/crate/unicode-ident/1.0.27/source/) | (MIT OR Apache-2.0) AND Unicode-3.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91, LICENSE-UNICODE #f7db81051789b729 |
| [unicode-linebreak 0.1.5](https://docs.rs/crate/unicode-linebreak/0.1.5/source/) | Apache-2.0 | LICENSE #c71d239df91726fc |
| [unicode-script 0.5.9](https://docs.rs/crate/unicode-script/0.5.9/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #7cbb56d1b5d83d73, LICENSE-MIT #7ad3ea8ca3caf894 |
| [unicode-segmentation 1.14.0](https://docs.rs/crate/unicode-segmentation/1.14.0/source/) | MIT OR Apache-2.0 | COPYRIGHT #23860c2a7b5d96b2, LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #7b63ecd5f1902af1 |
| [unicode-width 0.2.3](https://docs.rs/crate/unicode-width/0.2.3/source/) | MIT OR Apache-2.0 | COPYRIGHT #23860c2a7b5d96b2, LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #7b63ecd5f1902af1 |
| [untrusted 0.9.0](https://docs.rs/crate/untrusted/0.9.0/source/) | ISC | LICENSE.txt #7abd9b6960dcf7d4 |
| [url 2.5.9](https://docs.rs/crate/url/2.5.9/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #b38f11f6096706e6 |
| [utf-8 0.7.6](https://docs.rs/crate/utf-8/0.7.6/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #62c7a1e35f564068, LICENSE-MIT #23f18e03dc49df91 |
| [utf8_iter 1.1.0](https://docs.rs/crate/utf8_iter/1.1.0/source/) | Apache-2.0 OR MIT | COPYRIGHT #c30152c94a6d75e0, LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #3fa4ca83dcc92378 |
| [utf_types 1.0.0](https://docs.rs/crate/utf_types/1.0.0/source/) | Apache-2.0 OR MIT | COPYRIGHT #3210be7332b5bdf4, LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #3fa4ca83dcc92378 |
| [uuid 1.29.3](https://docs.rs/crate/uuid/1.29.3/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #436bc5a105d8e57d |
| [vcpkg 0.2.15](https://docs.rs/crate/vcpkg/0.2.15/source/) | MIT/Apache-2.0 | LICENSE-APACHE #60c93a31f490375a, LICENSE-MIT #016d20f335060a70 |
| [version_check 0.9.5](https://docs.rs/crate/version_check/0.9.5/source/) | MIT/Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #b7e650f3fce5c532 |
| [want 0.3.2](https://docs.rs/crate/want/0.3.2/source/) | MIT | LICENSE #a65f5d0a945d2677 |
| [wasi 0.11.1+wasi-snapshot-preview1](https://docs.rs/crate/wasi/0.11.1+wasi-snapshot-preview1/source/) | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-Apache-2.0_WITH_LLVM-exception #268872b9816f90fd, LICENSE-MIT #23f18e03dc49df91 |
| [wasip2 1.0.4+wasi-0.2.12](https://docs.rs/crate/wasip2/1.0.4+wasi-0.2.12/source/) | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-Apache-2.0_WITH_LLVM-exception #268872b9816f90fd, LICENSE-MIT #23f18e03dc49df91 |
| [wasm-bindgen 0.2.130](https://docs.rs/crate/wasm-bindgen/0.2.130/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [wasm-bindgen-futures 0.4.80](https://docs.rs/crate/wasm-bindgen-futures/0.4.80/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [wasm-bindgen-macro 0.2.130](https://docs.rs/crate/wasm-bindgen-macro/0.2.130/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [wasm-bindgen-macro-support 0.2.130](https://docs.rs/crate/wasm-bindgen-macro-support/0.2.130/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [wasm-bindgen-shared 0.2.130](https://docs.rs/crate/wasm-bindgen-shared/0.2.130/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [wayland-backend 0.3.17](https://docs.rs/crate/wayland-backend/0.3.17/source/) | MIT | LICENSE.txt #1cb6f4dee8c649f1 |
| [wayland-client 0.31.15](https://docs.rs/crate/wayland-client/0.31.15/source/) | MIT | LICENSE.txt #1cb6f4dee8c649f1 |
| [wayland-csd-frame 0.3.0](https://docs.rs/crate/wayland-csd-frame/0.3.0/source/) | MIT | LICENSE #c138726a726ac37b |
| [wayland-cursor 0.31.14](https://docs.rs/crate/wayland-cursor/0.31.14/source/) | MIT | LICENSE.txt #1cb6f4dee8c649f1 |
| [wayland-protocols 0.32.13](https://docs.rs/crate/wayland-protocols/0.32.13/source/) | MIT | LICENSE.txt #1cb6f4dee8c649f1 |
| [wayland-protocols-plasma 0.3.12](https://docs.rs/crate/wayland-protocols-plasma/0.3.12/source/) | MIT | LICENSE.txt #1cb6f4dee8c649f1 |
| [wayland-protocols-wlr 0.3.12](https://docs.rs/crate/wayland-protocols-wlr/0.3.12/source/) | MIT | LICENSE.txt #1cb6f4dee8c649f1 |
| [wayland-scanner 0.31.11](https://docs.rs/crate/wayland-scanner/0.31.11/source/) | MIT | LICENSE.txt #1cb6f4dee8c649f1 |
| [wayland-sys 0.31.11](https://docs.rs/crate/wayland-sys/0.31.11/source/) | MIT | LICENSE.txt #1cb6f4dee8c649f1 |
| [web-sys 0.3.107](https://docs.rs/crate/web-sys/0.3.107/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #378f5840b258e277 |
| [web-time 1.1.0](https://docs.rs/crate/web-time/1.1.0/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #54a744942eb3fa63, LICENSE-MIT #f428305bbf2e70fb |
| [webpki-roots 1.0.12](https://docs.rs/crate/webpki-roots/1.0.12/source/) | CDLA-Permissive-2.0 | LICENSE #e271993808fec50a |
| [wgpu 30.0.2](https://docs.rs/crate/wgpu/30.0.2/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #dc0d97139e820581 |
| [wgpu-core 30.0.2](https://docs.rs/crate/wgpu-core/30.0.2/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #dc0d97139e820581 |
| [wgpu-core-deps-apple 30.0.2](https://docs.rs/crate/wgpu-core-deps-apple/30.0.2/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #dc0d97139e820581 |
| [wgpu-core-deps-windows-linux-android 30.0.2](https://docs.rs/crate/wgpu-core-deps-windows-linux-android/30.0.2/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #dc0d97139e820581 |
| [wgpu-hal 30.0.2](https://docs.rs/crate/wgpu-hal/30.0.2/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #dc0d97139e820581 |
| [wgpu-naga-bridge 30.0.2](https://docs.rs/crate/wgpu-naga-bridge/30.0.2/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #dc0d97139e820581 |
| [wgpu-types 30.0.2](https://docs.rs/crate/wgpu-types/30.0.2/source/) | MIT OR Apache-2.0 | LICENSE.APACHE #a6cba85bc92e0cff, LICENSE.MIT #dc0d97139e820581 |
| [which 4.4.2](https://docs.rs/crate/which/4.4.2/source/) | MIT | LICENSE.txt #0041560f5d419c30 |
| [windows 0.62.2](https://docs.rs/crate/windows/0.62.2/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-collections 0.3.2](https://docs.rs/crate/windows-collections/0.3.2/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-core 0.62.2](https://docs.rs/crate/windows-core/0.62.2/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-future 0.3.2](https://docs.rs/crate/windows-future/0.3.2/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-implement 0.60.2](https://docs.rs/crate/windows-implement/0.60.2/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-interface 0.59.3](https://docs.rs/crate/windows-interface/0.59.3/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-link 0.100.0](https://docs.rs/crate/windows-link/0.100.0/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-link 0.101.0](https://docs.rs/crate/windows-link/0.101.0/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-link 0.2.1](https://docs.rs/crate/windows-link/0.2.1/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-numerics 0.3.1](https://docs.rs/crate/windows-numerics/0.3.1/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-registry 0.101.0](https://docs.rs/crate/windows-registry/0.101.0/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-result 0.101.0](https://docs.rs/crate/windows-result/0.101.0/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-result 0.4.1](https://docs.rs/crate/windows-result/0.4.1/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-strings 0.101.0](https://docs.rs/crate/windows-strings/0.101.0/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-strings 0.5.1](https://docs.rs/crate/windows-strings/0.5.1/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-sys 0.101.0](https://docs.rs/crate/windows-sys/0.101.0/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-sys 0.52.0](https://docs.rs/crate/windows-sys/0.52.0/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-sys 0.61.2](https://docs.rs/crate/windows-sys/0.61.2/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-targets 0.52.6](https://docs.rs/crate/windows-targets/0.52.6/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows-threading 0.2.1](https://docs.rs/crate/windows-threading/0.2.1/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows_aarch64_gnullvm 0.52.6](https://docs.rs/crate/windows_aarch64_gnullvm/0.52.6/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows_aarch64_msvc 0.52.6](https://docs.rs/crate/windows_aarch64_msvc/0.52.6/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows_i686_gnu 0.52.6](https://docs.rs/crate/windows_i686_gnu/0.52.6/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows_i686_gnullvm 0.52.6](https://docs.rs/crate/windows_i686_gnullvm/0.52.6/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows_i686_msvc 0.52.6](https://docs.rs/crate/windows_i686_msvc/0.52.6/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows_x86_64_gnu 0.52.6](https://docs.rs/crate/windows_x86_64_gnu/0.52.6/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows_x86_64_gnullvm 0.52.6](https://docs.rs/crate/windows_x86_64_gnullvm/0.52.6/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [windows_x86_64_msvc 0.52.6](https://docs.rs/crate/windows_x86_64_msvc/0.52.6/source/) | MIT OR Apache-2.0 | license-apache-2.0 #c16f8dcf1a368b83, license-mit #c2cfccb812fe4821 |
| [winit 0.30.13](https://docs.rs/crate/winit/0.30.13/source/) | Apache-2.0 | LICENSE #6dc0e068dcf3a5bc |
| [winnow 1.0.5](https://docs.rs/crate/winnow/1.0.5/source/) | MIT | LICENSE-MIT #cb5aedb296c5246d |
| [winresource 0.1.34](https://docs.rs/crate/winresource/0.1.34/source/) | MIT | LICENSE #3564da09711c4756 |
| [wit-bindgen 0.57.1](https://docs.rs/crate/wit-bindgen/0.57.1/source/) | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | LICENSE-APACHE #a60eea8175145316, LICENSE-Apache-2.0_WITH_LLVM-exception #268872b9816f90fd, LICENSE-MIT #23f18e03dc49df91 |
| [wl-clipboard-rs 0.9.5](https://docs.rs/crate/wl-clipboard-rs/0.9.5/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #a60eea8175145316, LICENSE-MIT #d0235d2a1f657b6f |
| [writeable 0.6.4](https://docs.rs/crate/writeable/0.6.4/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [x11-dl 2.21.0](https://docs.rs/crate/x11-dl/2.21.0/source/) | MIT | LICENSE-MIT #23f18e03dc49df91 |
| [x11rb 0.13.2](https://docs.rs/crate/x11rb/0.13.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #a72561f47c1f6655 |
| [x11rb-protocol 0.13.2](https://docs.rs/crate/x11rb-protocol/0.13.2/source/) | MIT OR Apache-2.0 | LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #a72561f47c1f6655 |
| [xcursor 0.3.12](https://docs.rs/crate/xcursor/0.3.12/source/) | MIT | LICENSE #31dc8e96da19f1bb |
| [xkbcommon-dl 0.4.2](https://docs.rs/crate/xkbcommon-dl/0.4.2/source/) | MIT | LICENSE #d1459611105ccc28 |
| [xkeysym 0.2.1](https://docs.rs/crate/xkeysym/0.2.1/source/) | MIT OR Apache-2.0 OR Zlib | LICENSE-APACHE #d4aca2f5936fa638, LICENSE-MIT #875e64a5df9f892e, LICENSE-ZLIB #319736510aa7dbd6 |
| [yazi 0.2.2](https://docs.rs/crate/yazi/0.2.2/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #7cfd738c53d61c79, LICENSE-MIT #df62e3ef3f207c91 |
| [yoke 0.8.4](https://docs.rs/crate/yoke/0.8.4/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [yoke-derive 0.8.4](https://docs.rs/crate/yoke-derive/0.8.4/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [zbus 5.19.0](https://docs.rs/crate/zbus/5.19.0/source/) | MIT | LICENSE #260e4ff3fc493695 |
| [zbus-lockstep 0.5.2](https://docs.rs/crate/zbus-lockstep/0.5.2/source/) | MIT | LICENSE-MIT #23f18e03dc49df91 |
| [zbus-lockstep-macros 0.5.2](https://docs.rs/crate/zbus-lockstep-macros/0.5.2/source/) | MIT | LICENSE-MIT #23f18e03dc49df91 |
| [zbus_macros 5.19.0](https://docs.rs/crate/zbus_macros/5.19.0/source/) | MIT | LICENSE #260e4ff3fc493695 |
| [zbus_names 4.3.5](https://docs.rs/crate/zbus_names/4.3.5/source/) | MIT | LICENSE #260e4ff3fc493695 |
| [zbus_xml 5.2.1](https://docs.rs/crate/zbus_xml/5.2.1/source/) | MIT | LICENSE #260e4ff3fc493695 |
| [zcheapstr 1.4.0](https://docs.rs/crate/zcheapstr/1.4.0/source/) | MIT | LICENSE #59871bb1612f8a05 |
| [zeno 0.3.3](https://docs.rs/crate/zeno/0.3.3/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #7cfd738c53d61c79, LICENSE-MIT #34dff8202d63e6df |
| [zerocopy 0.8.66](https://docs.rs/crate/zerocopy/0.8.66/source/) | BSD-2-Clause OR Apache-2.0 OR MIT | LICENSE-APACHE #9d185ac6703c4b04, LICENSE-BSD #83c1763356e822ad, LICENSE-MIT #1a2f5c12ddc934d5 |
| [zerocopy-derive 0.8.66](https://docs.rs/crate/zerocopy-derive/0.8.66/source/) | BSD-2-Clause OR Apache-2.0 OR MIT | LICENSE-APACHE #9d185ac6703c4b04, LICENSE-BSD #83c1763356e822ad, LICENSE-MIT #1a2f5c12ddc934d5 |
| [zerofrom 0.1.8](https://docs.rs/crate/zerofrom/0.1.8/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [zerofrom-derive 0.1.8](https://docs.rs/crate/zerofrom-derive/0.1.8/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [zeroize 1.9.2](https://docs.rs/crate/zeroize/1.9.2/source/) | Apache-2.0 OR MIT | LICENSE-APACHE #cfc7749b96f63bd3, LICENSE-MIT #8c7516d4b27b1e49 |
| [zerotrie 0.2.5](https://docs.rs/crate/zerotrie/0.2.5/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [zerovec 0.11.9](https://docs.rs/crate/zerovec/0.11.9/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [zerovec-derive 0.11.7](https://docs.rs/crate/zerovec-derive/0.11.7/source/) | Unicode-3.0 | LICENSE #f367c1b8e1aa2624 |
| [zlib-rs 0.6.10](https://docs.rs/crate/zlib-rs/0.6.10/source/) | Zlib | LICENSE #e72111c52b7d96eb |
| [zmij 1.0.23](https://docs.rs/crate/zmij/1.0.23/source/) | MIT | LICENSE-MIT #23f18e03dc49df91 |
| [zune-core 0.5.5](https://docs.rs/crate/zune-core/0.5.5/source/) | MIT OR Apache-2.0 OR Zlib | LICENSE-APACHE #c71d239df91726fc, LICENSE-MIT #d30047bca3b51663, LICENSE-ZLIB #d201d14804d3bcd3 |
| [zune-jpeg 0.5.17](https://docs.rs/crate/zune-jpeg/0.5.17/source/) | MIT OR Apache-2.0 OR Zlib | LICENSE-APACHE #c71d239df91726fc, LICENSE-MIT #d30047bca3b51663, LICENSE-ZLIB #d201d14804d3bcd3 |
| [zvariant 5.15.1](https://docs.rs/crate/zvariant/5.15.1/source/) | MIT | LICENSE #260e4ff3fc493695 |
| [zvariant_derive 5.15.1](https://docs.rs/crate/zvariant_derive/5.15.1/source/) | MIT | LICENSE #260e4ff3fc493695 |
| [zvariant_utils 4.2.0](https://docs.rs/crate/zvariant_utils/4.2.0/source/) | MIT | LICENSE #23f18e03dc49df91 |
