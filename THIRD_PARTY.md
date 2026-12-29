# Third-party software and assets

Terust's original software is licensed under [GPL-3.0-only](LICENSE). The desktop client, its Rust libraries and the self-hosted Worker are covered by that license. External projects retain their own copyrights, license terms and trademarks. Terust is an independent project without affiliation or endorsement by the products named in compatibility settings and documentation.

## Assets

- The [application icon](apps/desktop/macos/Terust.png) was generated for Terust with AI assistance. It retains its provenance metadata. The project includes it under the same terms as the code to the extent rights are held by the contributors.
- The terminal palettes in `apps/desktop/src/terminal/themes.rs` use Terust's color ramps. Older theme names are lookup keys for saved configurations. No third-party theme files or font binaries are bundled. Font choices refer to fonts installed on the user's system.
- The desktop icons in `apps/desktop/src/icons.rs` are inline vector shapes. Do not add vendor logos, screenshots, fonts or other third-party assets without documenting their origin and permission to redistribute them.
- The [desktop guide](docs/guide.md) and READMEs use Terust window captures made with a separate in-memory vault, fictional hosts and simulated terminal output. They show the application's own views. No external service was queried for the displayed results.

### Agent icons

The Agents view embeds `codex-color.svg`, `claude.svg` and `cursor.svg` from [Lobe Icons](https://github.com/lobehub/lobe-icons) ([icons-static-svg 1.107.0](https://www.npmjs.com/package/@lobehub/icons-static-svg/v/1.107.0)). The SVG paths are embedded in `apps/desktop/src/icons.rs` with sizing and backgrounds for the desktop UI. The following license covers the icon artwork from that project. Product names and marks belong to their respective owners.

MIT License

Copyright (c) 2023 LobeHub

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Source dependency inventory

The table lists **952 external Rust package versions** resolved from `Cargo.lock`, including build, test and platform-specific dependencies. Crates are fetched separately by Cargo. Each link points to the exact upstream release. License expressions are preserved as declared, including older slash notation. To reproduce this inventory with Cargo, select packages with a non-null `source` from `cargo metadata --format-version 1 --locked` and compare the `name`, `version` and `license` fields.

- For `self_cell`, use the Apache-2.0 option. For `r-efi`, use MIT. Honor all parts of expressions joined by `AND`, including ring's Apache-2.0 and ISC notices and Unicode data notices.
- Keep the MPL-2.0 notices and corresponding source for `cbindgen`, `dwrote` and `option-ext` wherever applicable. These upstream crates have not been modified here.
- The Cloudflare scripts use a local Wrangler installation. See `sync-server/cloudflare/package-lock.json` for versions, integrity hashes and licenses. The source tree does not include Wrangler, Node.js or their dependencies.

## Binary distribution

GPUI 0.2.2 pulls in `zed-async-tar`, whose `xattr` 0.2 dependency uses a Linux constant removed from `libc`. The local GPL-licensed package `crates/xattr-compat` provides its single required API by re-exporting `xattr::set` from the registry version listed below. No upstream source is vendored.

- Release builds embed [QuickJS 2025-09-13](https://bellard.org/quickjs/) as a shared Wasm runtime. The QuickJS license is included in Resources/QuickJS-LICENSE.txt and the release notices. The dependency archive contains the verified upstream source tarball.

[Release packaging](docs/release.md) includes the application license, a shared THIRD-PARTY-NOTICES.txt file for macOS arm64, Windows x64 and Linux amd64 and matching project and dependency source archives. The notices use cargo-about and supplemental upstream files. Standard license text may be substituted where a crate omits a license file. Check upstream attribution, bundled native code and data before publication, including root certificates, Unicode data, SQLite and cryptography. Refresh this inventory whenever the lockfile changes.

| Crate | Version | Upstream license expression |
| --- | --- | --- |
| [addr2line](https://crates.io/crates/addr2line/0.25.1) | 0.25.1 | `Apache-2.0 OR MIT` |
| [addr2line](https://crates.io/crates/addr2line/0.26.1) | 0.26.1 | `Apache-2.0 OR MIT` |
| [adler2](https://crates.io/crates/adler2/2.0.1) | 2.0.1 | `0BSD OR MIT OR Apache-2.0` |
| [aead](https://crates.io/crates/aead/0.6.1) | 0.6.1 | `MIT OR Apache-2.0` |
| [aes](https://crates.io/crates/aes/0.8.4) | 0.8.4 | `MIT OR Apache-2.0` |
| [aes](https://crates.io/crates/aes/0.9.4) | 0.9.4 | `MIT OR Apache-2.0` |
| [aes-gcm](https://crates.io/crates/aes-gcm/0.11.1) | 0.11.1 | `Apache-2.0 OR MIT` |
| [ahash](https://crates.io/crates/ahash/0.8.16) | 0.8.16 | `MIT OR Apache-2.0` |
| [aho-corasick](https://crates.io/crates/aho-corasick/1.1.5) | 1.1.5 | `Unlicense OR MIT` |
| [alacritty_terminal](https://crates.io/crates/alacritty_terminal/0.26.0) | 0.26.0 | `Apache-2.0` |
| [aligned](https://crates.io/crates/aligned/0.4.3) | 0.4.3 | `MIT OR Apache-2.0` |
| [aligned-vec](https://crates.io/crates/aligned-vec/0.6.4) | 0.6.4 | `MIT` |
| [allocator-api2](https://crates.io/crates/allocator-api2/0.2.22) | 0.2.22 | `MIT OR Apache-2.0` |
| [android_system_properties](https://crates.io/crates/android_system_properties/0.1.7) | 0.1.7 | `MIT OR Apache-2.0` |
| [anyhow](https://crates.io/crates/anyhow/1.0.105) | 1.0.105 | `MIT OR Apache-2.0` |
| [ar_archive_writer](https://crates.io/crates/ar_archive_writer/0.5.5) | 0.5.5 | `Apache-2.0 WITH LLVM-exception` |
| [arbitrary](https://crates.io/crates/arbitrary/1.5.0) | 1.5.0 | `MIT OR Apache-2.0` |
| [arc-swap](https://crates.io/crates/arc-swap/1.9.5) | 1.9.5 | `MIT OR Apache-2.0` |
| [arg_enum_proc_macro](https://crates.io/crates/arg_enum_proc_macro/0.3.4) | 0.3.4 | `MIT` |
| [argon2](https://crates.io/crates/argon2/0.6.0) | 0.6.0 | `MIT OR Apache-2.0` |
| [arrayref](https://crates.io/crates/arrayref/0.3.9) | 0.3.9 | `BSD-2-Clause` |
| [arrayvec](https://crates.io/crates/arrayvec/0.7.9) | 0.7.9 | `MIT OR Apache-2.0` |
| [as-raw-xcb-connection](https://crates.io/crates/as-raw-xcb-connection/1.0.1) | 1.0.1 | `MIT OR Apache-2.0` |
| [as-slice](https://crates.io/crates/as-slice/0.2.1) | 0.2.1 | `MIT OR Apache-2.0` |
| [ash](https://crates.io/crates/ash/0.38.0+1.3.281) | 0.38.0+1.3.281 | `MIT OR Apache-2.0` |
| [ash-window](https://crates.io/crates/ash-window/0.13.0) | 0.13.0 | `MIT OR Apache-2.0` |
| [ashpd](https://crates.io/crates/ashpd/0.11.1) | 0.11.1 | `MIT` |
| [ashpd](https://crates.io/crates/ashpd/0.12.3) | 0.12.3 | `MIT` |
| [async-broadcast](https://crates.io/crates/async-broadcast/0.7.2) | 0.7.2 | `MIT OR Apache-2.0` |
| [async-channel](https://crates.io/crates/async-channel/1.9.0) | 1.9.0 | `Apache-2.0 OR MIT` |
| [async-channel](https://crates.io/crates/async-channel/2.5.0) | 2.5.0 | `Apache-2.0 OR MIT` |
| [async-compression](https://crates.io/crates/async-compression/0.4.54) | 0.4.54 | `MIT OR Apache-2.0` |
| [async-executor](https://crates.io/crates/async-executor/1.14.1) | 1.14.1 | `Apache-2.0 OR MIT` |
| [async-fs](https://crates.io/crates/async-fs/2.3.0) | 2.3.0 | `Apache-2.0 OR MIT` |
| [async-global-executor](https://crates.io/crates/async-global-executor/2.4.1) | 2.4.1 | `Apache-2.0 OR MIT` |
| [async-io](https://crates.io/crates/async-io/2.6.0) | 2.6.0 | `Apache-2.0 OR MIT` |
| [async-lock](https://crates.io/crates/async-lock/3.5.0) | 3.5.0 | `Apache-2.0 OR MIT` |
| [async-net](https://crates.io/crates/async-net/2.0.0) | 2.0.0 | `Apache-2.0 OR MIT` |
| [async-process](https://crates.io/crates/async-process/2.6.0) | 2.6.0 | `Apache-2.0 OR MIT` |
| [async-recursion](https://crates.io/crates/async-recursion/1.2.0) | 1.2.0 | `MIT OR Apache-2.0` |
| [async-signal](https://crates.io/crates/async-signal/0.2.15) | 0.2.15 | `Apache-2.0 OR MIT` |
| [async-std](https://crates.io/crates/async-std/1.13.2) | 1.13.2 | `Apache-2.0 OR MIT` |
| [async-task](https://crates.io/crates/async-task/4.8.0) | 4.8.0 | `Apache-2.0 OR MIT` |
| [async-trait](https://crates.io/crates/async-trait/0.1.92) | 0.1.92 | `MIT OR Apache-2.0` |
| [async_zip](https://crates.io/crates/async_zip/0.0.17) | 0.0.17 | `MIT` |
| [atomic](https://crates.io/crates/atomic/0.5.3) | 0.5.3 | `Apache-2.0/MIT` |
| [atomic-waker](https://crates.io/crates/atomic-waker/1.1.2) | 1.1.2 | `Apache-2.0 OR MIT` |
| [autocfg](https://crates.io/crates/autocfg/1.5.1) | 1.5.1 | `Apache-2.0 OR MIT` |
| [av-scenechange](https://crates.io/crates/av-scenechange/0.14.1) | 0.14.1 | `MIT` |
| [av1-grain](https://crates.io/crates/av1-grain/0.2.5) | 0.2.5 | `BSD-2-Clause` |
| [avif-serialize](https://crates.io/crates/avif-serialize/0.8.9) | 0.8.9 | `BSD-3-Clause` |
| [backtrace](https://crates.io/crates/backtrace/0.3.76) | 0.3.76 | `MIT OR Apache-2.0` |
| [base16ct](https://crates.io/crates/base16ct/1.0.0) | 1.0.0 | `Apache-2.0 OR MIT` |
| [base62](https://crates.io/crates/base62/2.2.6) | 2.2.6 | `MIT` |
| [base64](https://crates.io/crates/base64/0.22.1) | 0.22.1 | `MIT OR Apache-2.0` |
| [base64](https://crates.io/crates/base64/0.23.1) | 0.23.1 | `MIT OR Apache-2.0` |
| [base64ct](https://crates.io/crates/base64ct/1.8.3) | 1.8.3 | `Apache-2.0 OR MIT` |
| [bcrypt-pbkdf](https://crates.io/crates/bcrypt-pbkdf/0.11.0) | 0.11.0 | `MIT OR Apache-2.0` |
| [bindgen](https://crates.io/crates/bindgen/0.71.1) | 0.71.1 | `BSD-3-Clause` |
| [bit-set](https://crates.io/crates/bit-set/0.8.0) | 0.8.0 | `Apache-2.0 OR MIT` |
| [bit-vec](https://crates.io/crates/bit-vec/0.8.0) | 0.8.0 | `Apache-2.0 OR MIT` |
| [bit_field](https://crates.io/crates/bit_field/0.10.4) | 0.10.4 | `MIT OR Apache-2.0` |
| [bitflags](https://crates.io/crates/bitflags/1.3.2) | 1.3.2 | `MIT/Apache-2.0` |
| [bitflags](https://crates.io/crates/bitflags/2.13.2) | 2.13.2 | `MIT OR Apache-2.0` |
| [bitstream-io](https://crates.io/crates/bitstream-io/4.10.0) | 4.10.0 | `MIT/Apache-2.0` |
| [blade-graphics](https://crates.io/crates/blade-graphics/0.7.1) | 0.7.1 | `MIT` |
| [blade-macros](https://crates.io/crates/blade-macros/0.3.0) | 0.3.0 | `MIT` |
| [blade-util](https://crates.io/crates/blade-util/0.3.0) | 0.3.0 | `MIT` |
| [blake2](https://crates.io/crates/blake2/0.11.0) | 0.11.0 | `MIT OR Apache-2.0` |
| [block](https://crates.io/crates/block/0.1.6) | 0.1.6 | `MIT` |
| [block-buffer](https://crates.io/crates/block-buffer/0.10.4) | 0.10.4 | `MIT OR Apache-2.0` |
| [block-buffer](https://crates.io/crates/block-buffer/0.12.2) | 0.12.2 | `MIT OR Apache-2.0` |
| [block-padding](https://crates.io/crates/block-padding/0.3.3) | 0.3.3 | `MIT OR Apache-2.0` |
| [block-padding](https://crates.io/crates/block-padding/0.4.2) | 0.4.2 | `MIT OR Apache-2.0` |
| [block2](https://crates.io/crates/block2/0.6.2) | 0.6.2 | `MIT` |
| [blocking](https://crates.io/crates/blocking/1.7.0) | 1.7.0 | `Apache-2.0 OR MIT` |
| [blowfish](https://crates.io/crates/blowfish/0.10.0) | 0.10.0 | `MIT OR Apache-2.0` |
| [bstr](https://crates.io/crates/bstr/1.14.0) | 1.14.0 | `MIT OR Apache-2.0` |
| [built](https://crates.io/crates/built/0.8.1) | 0.8.1 | `MIT` |
| [bumpalo](https://crates.io/crates/bumpalo/3.20.4) | 3.20.4 | `MIT OR Apache-2.0` |
| [bytemuck](https://crates.io/crates/bytemuck/1.25.2) | 1.25.2 | `Zlib OR Apache-2.0 OR MIT` |
| [bytemuck_derive](https://crates.io/crates/bytemuck_derive/1.12.1) | 1.12.1 | `Zlib OR Apache-2.0 OR MIT` |
| [byteorder](https://crates.io/crates/byteorder/1.5.1) | 1.5.1 | `Unlicense OR MIT` |
| [byteorder-lite](https://crates.io/crates/byteorder-lite/0.1.0) | 0.1.0 | `Unlicense OR MIT` |
| [bytes](https://crates.io/crates/bytes/1.12.2) | 1.12.2 | `MIT` |
| [calloop](https://crates.io/crates/calloop/0.13.0) | 0.13.0 | `MIT` |
| [calloop-wayland-source](https://crates.io/crates/calloop-wayland-source/0.3.0) | 0.3.0 | `MIT` |
| [cbc](https://crates.io/crates/cbc/0.1.2) | 0.1.2 | `MIT OR Apache-2.0` |
| [cbc](https://crates.io/crates/cbc/0.2.1) | 0.2.1 | `MIT OR Apache-2.0` |
| [cbindgen](https://crates.io/crates/cbindgen/0.28.0) | 0.28.0 | `MPL-2.0` |
| [cc](https://crates.io/crates/cc/1.13.0) | 1.13.0 | `MIT OR Apache-2.0` |
| [cexpr](https://crates.io/crates/cexpr/0.6.0) | 0.6.0 | `Apache-2.0/MIT` |
| [cfg-if](https://crates.io/crates/cfg-if/1.0.5) | 1.0.5 | `MIT OR Apache-2.0` |
| [cfg_aliases](https://crates.io/crates/cfg_aliases/0.1.1) | 0.1.1 | `MIT` |
| [cfg_aliases](https://crates.io/crates/cfg_aliases/0.2.2) | 0.2.2 | `MIT` |
| [cgl](https://crates.io/crates/cgl/0.3.2) | 0.3.2 | `MIT / Apache-2.0` |
| [chacha20](https://crates.io/crates/chacha20/0.10.2) | 0.10.2 | `MIT OR Apache-2.0` |
| [chacha20poly1305](https://crates.io/crates/chacha20poly1305/0.11.0) | 0.11.0 | `Apache-2.0 OR MIT` |
| [chrono](https://crates.io/crates/chrono/0.4.45) | 0.4.45 | `MIT OR Apache-2.0` |
| [cipher](https://crates.io/crates/cipher/0.4.4) | 0.4.4 | `MIT OR Apache-2.0` |
| [cipher](https://crates.io/crates/cipher/0.5.2) | 0.5.2 | `MIT OR Apache-2.0` |
| [clang-sys](https://crates.io/crates/clang-sys/1.9.1) | 1.9.1 | `Apache-2.0` |
| [cmov](https://crates.io/crates/cmov/0.5.4) | 0.5.4 | `Apache-2.0 OR MIT` |
| [cobs](https://crates.io/crates/cobs/0.3.0) | 0.3.0 | `MIT OR Apache-2.0` |
| [cocoa](https://crates.io/crates/cocoa/0.25.0) | 0.25.0 | `MIT OR Apache-2.0` |
| [cocoa](https://crates.io/crates/cocoa/0.26.0) | 0.26.0 | `MIT OR Apache-2.0` |
| [cocoa-foundation](https://crates.io/crates/cocoa-foundation/0.1.2) | 0.1.2 | `MIT OR Apache-2.0` |
| [cocoa-foundation](https://crates.io/crates/cocoa-foundation/0.2.0) | 0.2.0 | `MIT OR Apache-2.0` |
| [codespan-reporting](https://crates.io/crates/codespan-reporting/0.12.0) | 0.12.0 | `Apache-2.0` |
| [color_quant](https://crates.io/crates/color_quant/1.1.0) | 1.1.0 | `MIT` |
| [command-fds](https://crates.io/crates/command-fds/0.3.4) | 0.3.4 | `Apache-2.0` |
| [compression-codecs](https://crates.io/crates/compression-codecs/0.4.49) | 0.4.49 | `MIT OR Apache-2.0` |
| [compression-core](https://crates.io/crates/compression-core/0.4.34) | 0.4.34 | `MIT OR Apache-2.0` |
| [concurrent-queue](https://crates.io/crates/concurrent-queue/2.5.0) | 2.5.0 | `Apache-2.0 OR MIT` |
| [const-oid](https://crates.io/crates/const-oid/0.10.3) | 0.10.3 | `Apache-2.0 OR MIT` |
| [const-random](https://crates.io/crates/const-random/0.1.20) | 0.1.20 | `MIT OR Apache-2.0` |
| [const-random-macro](https://crates.io/crates/const-random-macro/0.1.18) | 0.1.18 | `MIT OR Apache-2.0` |
| [convert_case](https://crates.io/crates/convert_case/0.4.0) | 0.4.0 | `MIT` |
| [core-foundation](https://crates.io/crates/core-foundation/0.9.4) | 0.9.4 | `MIT OR Apache-2.0` |
| [core-foundation](https://crates.io/crates/core-foundation/0.10.0) | 0.10.0 | `MIT OR Apache-2.0` |
| [core-foundation-sys](https://crates.io/crates/core-foundation-sys/0.8.7) | 0.8.7 | `MIT OR Apache-2.0` |
| [core-graphics](https://crates.io/crates/core-graphics/0.23.2) | 0.23.2 | `MIT OR Apache-2.0` |
| [core-graphics](https://crates.io/crates/core-graphics/0.24.0) | 0.24.0 | `MIT OR Apache-2.0` |
| [core-graphics-helmer-fork](https://crates.io/crates/core-graphics-helmer-fork/0.24.0) | 0.24.0 | `MIT OR Apache-2.0` |
| [core-graphics-types](https://crates.io/crates/core-graphics-types/0.1.3) | 0.1.3 | `MIT OR Apache-2.0` |
| [core-graphics-types](https://crates.io/crates/core-graphics-types/0.2.0) | 0.2.0 | `MIT OR Apache-2.0` |
| [core-graphics2](https://crates.io/crates/core-graphics2/0.4.1) | 0.4.1 | `MIT OR Apache-2.0` |
| [core-text](https://crates.io/crates/core-text/21.0.0) | 21.0.0 | `MIT OR Apache-2.0` |
| [core-video](https://crates.io/crates/core-video/0.4.3) | 0.4.3 | `MIT OR Apache-2.0` |
| [core_detect](https://crates.io/crates/core_detect/1.0.0) | 1.0.0 | `MIT/Apache-2.0` |
| [core_maths](https://crates.io/crates/core_maths/0.1.1) | 0.1.1 | `MIT` |
| [cosmic-text](https://crates.io/crates/cosmic-text/0.14.2) | 0.14.2 | `MIT OR Apache-2.0` |
| [cpp_demangle](https://crates.io/crates/cpp_demangle/0.5.1) | 0.5.1 | `MIT OR Apache-2.0` |
| [cpubits](https://crates.io/crates/cpubits/0.1.1) | 0.1.1 | `MIT OR Apache-2.0` |
| [cpufeatures](https://crates.io/crates/cpufeatures/0.2.17) | 0.2.17 | `MIT OR Apache-2.0` |
| [cpufeatures](https://crates.io/crates/cpufeatures/0.3.1) | 0.3.1 | `MIT OR Apache-2.0` |
| [cranelift-assembler-x64](https://crates.io/crates/cranelift-assembler-x64/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-assembler-x64-meta](https://crates.io/crates/cranelift-assembler-x64-meta/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-bforest](https://crates.io/crates/cranelift-bforest/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-bitset](https://crates.io/crates/cranelift-bitset/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-codegen](https://crates.io/crates/cranelift-codegen/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-codegen-meta](https://crates.io/crates/cranelift-codegen-meta/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-codegen-shared](https://crates.io/crates/cranelift-codegen-shared/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-control](https://crates.io/crates/cranelift-control/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-entity](https://crates.io/crates/cranelift-entity/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-frontend](https://crates.io/crates/cranelift-frontend/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-isle](https://crates.io/crates/cranelift-isle/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-native](https://crates.io/crates/cranelift-native/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [cranelift-srcgen](https://crates.io/crates/cranelift-srcgen/0.139.1) | 0.139.1 | `Apache-2.0 WITH LLVM-exception` |
| [crc32fast](https://crates.io/crates/crc32fast/1.5.6) | 1.5.6 | `MIT OR Apache-2.0` |
| [crossbeam-deque](https://crates.io/crates/crossbeam-deque/0.8.8) | 0.8.8 | `MIT OR Apache-2.0` |
| [crossbeam-epoch](https://crates.io/crates/crossbeam-epoch/0.9.21) | 0.9.21 | `MIT OR Apache-2.0` |
| [crossbeam-queue](https://crates.io/crates/crossbeam-queue/0.3.14) | 0.3.14 | `MIT OR Apache-2.0` |
| [crossbeam-utils](https://crates.io/crates/crossbeam-utils/0.8.23) | 0.8.23 | `MIT OR Apache-2.0` |
| [crunchy](https://crates.io/crates/crunchy/0.2.4) | 0.2.4 | `MIT` |
| [crypto-bigint](https://crates.io/crates/crypto-bigint/0.7.12) | 0.7.12 | `Apache-2.0 OR MIT` |
| [crypto-common](https://crates.io/crates/crypto-common/0.1.7) | 0.1.7 | `MIT OR Apache-2.0` |
| [crypto-common](https://crates.io/crates/crypto-common/0.2.2) | 0.2.2 | `MIT OR Apache-2.0` |
| [crypto-primes](https://crates.io/crates/crypto-primes/0.7.2) | 0.7.2 | `Apache-2.0 OR MIT` |
| [csv](https://crates.io/crates/csv/1.4.0) | 1.4.0 | `Unlicense/MIT` |
| [csv-core](https://crates.io/crates/csv-core/0.1.13) | 0.1.13 | `Unlicense/MIT` |
| [ctor](https://crates.io/crates/ctor/0.4.3) | 0.4.3 | `Apache-2.0 OR MIT` |
| [ctor-proc-macro](https://crates.io/crates/ctor-proc-macro/0.0.6) | 0.0.6 | `Apache-2.0 OR MIT` |
| [ctr](https://crates.io/crates/ctr/0.10.1) | 0.10.1 | `MIT OR Apache-2.0` |
| [ctutils](https://crates.io/crates/ctutils/0.4.9) | 0.4.9 | `Apache-2.0 OR MIT` |
| [cursor-icon](https://crates.io/crates/cursor-icon/1.2.0) | 1.2.0 | `MIT OR Apache-2.0 OR Zlib` |
| [curve25519-dalek](https://crates.io/crates/curve25519-dalek/5.1.0) | 5.1.0 | `BSD-3-Clause` |
| [curve25519-dalek-derive](https://crates.io/crates/curve25519-dalek-derive/0.1.1) | 0.1.1 | `MIT/Apache-2.0` |
| [dashmap](https://crates.io/crates/dashmap/6.2.1) | 6.2.1 | `MIT` |
| [data-encoding](https://crates.io/crates/data-encoding/2.11.1) | 2.11.1 | `MIT` |
| [data-url](https://crates.io/crates/data-url/0.3.2) | 0.3.2 | `MIT OR Apache-2.0` |
| [deflate64](https://crates.io/crates/deflate64/0.1.12) | 0.1.12 | `MIT` |
| [delegate](https://crates.io/crates/delegate/0.13.5) | 0.13.5 | `MIT OR Apache-2.0` |
| [der](https://crates.io/crates/der/0.8.3) | 0.8.3 | `Apache-2.0 OR MIT` |
| [derive_more](https://crates.io/crates/derive_more/0.99.20) | 0.99.20 | `MIT` |
| [des](https://crates.io/crates/des/0.9.0) | 0.9.0 | `MIT OR Apache-2.0` |
| [digest](https://crates.io/crates/digest/0.10.7) | 0.10.7 | `MIT OR Apache-2.0` |
| [digest](https://crates.io/crates/digest/0.11.3) | 0.11.3 | `MIT OR Apache-2.0` |
| [dirs](https://crates.io/crates/dirs/4.0.0) | 4.0.0 | `MIT OR Apache-2.0` |
| [dirs](https://crates.io/crates/dirs/5.0.1) | 5.0.1 | `MIT OR Apache-2.0` |
| [dirs-sys](https://crates.io/crates/dirs-sys/0.3.7) | 0.3.7 | `MIT OR Apache-2.0` |
| [dirs-sys](https://crates.io/crates/dirs-sys/0.4.1) | 0.4.1 | `MIT OR Apache-2.0` |
| [dispatch](https://crates.io/crates/dispatch/0.2.0) | 0.2.0 | `MIT` |
| [dispatch2](https://crates.io/crates/dispatch2/0.3.1) | 0.3.1 | `Zlib OR Apache-2.0 OR MIT` |
| [displaydoc](https://crates.io/crates/displaydoc/0.2.7) | 0.2.7 | `MIT OR Apache-2.0` |
| [dlib](https://crates.io/crates/dlib/0.5.3) | 0.5.3 | `MIT` |
| [downcast-rs](https://crates.io/crates/downcast-rs/1.2.1) | 1.2.1 | `MIT/Apache-2.0` |
| [dtor](https://crates.io/crates/dtor/0.0.6) | 0.0.6 | `Apache-2.0 OR MIT` |
| [dtor-proc-macro](https://crates.io/crates/dtor-proc-macro/0.0.5) | 0.0.5 | `Apache-2.0 OR MIT` |
| [dunce](https://crates.io/crates/dunce/1.0.5) | 1.0.5 | `CC0-1.0 OR MIT-0 OR Apache-2.0` |
| [dwrote](https://crates.io/crates/dwrote/0.11.5) | 0.11.5 | `MPL-2.0` |
| [dyn-clone](https://crates.io/crates/dyn-clone/1.0.20) | 1.0.20 | `MIT OR Apache-2.0` |
| [ecdsa](https://crates.io/crates/ecdsa/0.17.1) | 0.17.1 | `Apache-2.0 OR MIT` |
| [ed25519](https://crates.io/crates/ed25519/3.0.0) | 3.0.0 | `Apache-2.0 OR MIT` |
| [ed25519-dalek](https://crates.io/crates/ed25519-dalek/3.0.0) | 3.0.0 | `BSD-3-Clause` |
| [either](https://crates.io/crates/either/1.19.0) | 1.19.0 | `MIT OR Apache-2.0` |
| [elliptic-curve](https://crates.io/crates/elliptic-curve/0.14.3) | 0.14.3 | `Apache-2.0 OR MIT` |
| [embed-resource](https://crates.io/crates/embed-resource/3.0.12) | 3.0.12 | `MIT` |
| [embedded-io](https://crates.io/crates/embedded-io/0.4.0) | 0.4.0 | `MIT OR Apache-2.0` |
| [embedded-io](https://crates.io/crates/embedded-io/0.6.1) | 0.6.1 | `MIT OR Apache-2.0` |
| [encoding_rs](https://crates.io/crates/encoding_rs/0.8.44) | 0.8.44 | `(Apache-2.0 OR MIT) AND BSD-3-Clause` |
| [endi](https://crates.io/crates/endi/1.1.1) | 1.1.1 | `MIT` |
| [enum-iterator](https://crates.io/crates/enum-iterator/2.3.0) | 2.3.0 | `0BSD` |
| [enum-iterator-derive](https://crates.io/crates/enum-iterator-derive/1.5.0) | 1.5.0 | `0BSD` |
| [enum_dispatch](https://crates.io/crates/enum_dispatch/0.3.13) | 0.3.13 | `MIT OR Apache-2.0` |
| [enumflags2](https://crates.io/crates/enumflags2/0.7.12) | 0.7.12 | `MIT OR Apache-2.0` |
| [enumflags2_derive](https://crates.io/crates/enumflags2_derive/0.7.12) | 0.7.12 | `MIT OR Apache-2.0` |
| [equator](https://crates.io/crates/equator/0.4.2) | 0.4.2 | `MIT` |
| [equator-macro](https://crates.io/crates/equator-macro/0.4.2) | 0.4.2 | `MIT` |
| [equivalent](https://crates.io/crates/equivalent/1.0.3) | 1.0.3 | `Apache-2.0 OR MIT` |
| [erased-serde](https://crates.io/crates/erased-serde/0.4.11) | 0.4.11 | `MIT OR Apache-2.0` |
| [errno](https://crates.io/crates/errno/0.3.15) | 0.3.15 | `MIT OR Apache-2.0` |
| [etagere](https://crates.io/crates/etagere/0.2.15) | 0.2.15 | `MIT/Apache-2.0` |
| [euclid](https://crates.io/crates/euclid/0.22.14) | 0.22.14 | `MIT OR Apache-2.0` |
| [event-listener](https://crates.io/crates/event-listener/2.5.3) | 2.5.3 | `Apache-2.0 OR MIT` |
| [event-listener](https://crates.io/crates/event-listener/5.4.2) | 5.4.2 | `Apache-2.0 OR MIT` |
| [event-listener-strategy](https://crates.io/crates/event-listener-strategy/0.5.4) | 0.5.4 | `Apache-2.0 OR MIT` |
| [exr](https://crates.io/crates/exr/1.74.3) | 1.74.3 | `BSD-3-Clause` |
| [fallible-iterator](https://crates.io/crates/fallible-iterator/0.3.0) | 0.3.0 | `MIT/Apache-2.0` |
| [fallible-streaming-iterator](https://crates.io/crates/fallible-streaming-iterator/0.1.9) | 0.1.9 | `MIT/Apache-2.0` |
| [fastrand](https://crates.io/crates/fastrand/1.9.0) | 1.9.0 | `Apache-2.0 OR MIT` |
| [fastrand](https://crates.io/crates/fastrand/2.5.0) | 2.5.0 | `Apache-2.0 OR MIT` |
| [fax](https://crates.io/crates/fax/0.2.7) | 0.2.7 | `MIT` |
| [fdeflate](https://crates.io/crates/fdeflate/0.3.7) | 0.3.7 | `MIT OR Apache-2.0` |
| [ff](https://crates.io/crates/ff/0.14.0) | 0.14.0 | `MIT/Apache-2.0` |
| [fiat-crypto](https://crates.io/crates/fiat-crypto/0.3.0) | 0.3.0 | `MIT OR Apache-2.0 OR BSD-1-Clause` |
| [filedescriptor](https://crates.io/crates/filedescriptor/0.8.3) | 0.8.3 | `MIT` |
| [filetime](https://crates.io/crates/filetime/0.2.30) | 0.2.30 | `MIT/Apache-2.0` |
| [find-msvc-tools](https://crates.io/crates/find-msvc-tools/0.1.17) | 0.1.17 | `MIT OR Apache-2.0` |
| [flate2](https://crates.io/crates/flate2/1.1.11) | 1.1.11 | `MIT OR Apache-2.0` |
| [float-cmp](https://crates.io/crates/float-cmp/0.9.0) | 0.9.0 | `MIT` |
| [float-ord](https://crates.io/crates/float-ord/0.3.2) | 0.3.2 | `MIT / Apache-2.0` |
| [float_next_after](https://crates.io/crates/float_next_after/1.0.0) | 1.0.0 | `MIT` |
| [fluent-uri](https://crates.io/crates/fluent-uri/0.1.4) | 0.1.4 | `MIT` |
| [flume](https://crates.io/crates/flume/0.11.1) | 0.11.1 | `Apache-2.0/MIT` |
| [fnv](https://crates.io/crates/fnv/1.0.7) | 1.0.7 | `Apache-2.0 / MIT` |
| [foldhash](https://crates.io/crates/foldhash/0.1.5) | 0.1.5 | `Zlib` |
| [foldhash](https://crates.io/crates/foldhash/0.2.0) | 0.2.0 | `Zlib` |
| [font-types](https://crates.io/crates/font-types/0.12.7) | 0.12.7 | `MIT OR Apache-2.0` |
| [fontconfig-parser](https://crates.io/crates/fontconfig-parser/0.5.9) | 0.5.9 | `MIT` |
| [fontdb](https://crates.io/crates/fontdb/0.16.2) | 0.16.2 | `MIT` |
| [fontdb](https://crates.io/crates/fontdb/0.23.0) | 0.23.0 | `MIT` |
| [foreign-types](https://crates.io/crates/foreign-types/0.5.0) | 0.5.0 | `MIT/Apache-2.0` |
| [foreign-types-macros](https://crates.io/crates/foreign-types-macros/0.2.4) | 0.2.4 | `MIT/Apache-2.0` |
| [foreign-types-shared](https://crates.io/crates/foreign-types-shared/0.3.1) | 0.3.1 | `MIT/Apache-2.0` |
| [form_urlencoded](https://crates.io/crates/form_urlencoded/1.2.3) | 1.2.3 | `MIT OR Apache-2.0` |
| [freetype-sys](https://crates.io/crates/freetype-sys/0.20.1) | 0.20.1 | `MIT` |
| [fsevent-sys](https://crates.io/crates/fsevent-sys/4.1.0) | 4.1.0 | `MIT` |
| [futf](https://crates.io/crates/futf/0.1.5) | 0.1.5 | `MIT / Apache-2.0` |
| [futures](https://crates.io/crates/futures/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [futures-channel](https://crates.io/crates/futures-channel/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [futures-core](https://crates.io/crates/futures-core/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [futures-executor](https://crates.io/crates/futures-executor/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [futures-io](https://crates.io/crates/futures-io/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [futures-lite](https://crates.io/crates/futures-lite/1.13.0) | 1.13.0 | `Apache-2.0 OR MIT` |
| [futures-lite](https://crates.io/crates/futures-lite/2.7.0) | 2.7.0 | `Apache-2.0 OR MIT` |
| [futures-macro](https://crates.io/crates/futures-macro/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [futures-sink](https://crates.io/crates/futures-sink/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [futures-task](https://crates.io/crates/futures-task/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [futures-util](https://crates.io/crates/futures-util/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [generic-array](https://crates.io/crates/generic-array/0.14.7) | 0.14.7 | `MIT` |
| [gethostname](https://crates.io/crates/gethostname/1.1.0) | 1.1.0 | `Apache-2.0` |
| [getrandom](https://crates.io/crates/getrandom/0.2.17) | 0.2.17 | `MIT OR Apache-2.0` |
| [getrandom](https://crates.io/crates/getrandom/0.3.4) | 0.3.4 | `MIT OR Apache-2.0` |
| [getrandom](https://crates.io/crates/getrandom/0.4.4) | 0.4.4 | `MIT OR Apache-2.0` |
| [ghash](https://crates.io/crates/ghash/0.6.0) | 0.6.0 | `Apache-2.0 OR MIT` |
| [gif](https://crates.io/crates/gif/0.14.2) | 0.14.2 | `MIT OR Apache-2.0` |
| [gimli](https://crates.io/crates/gimli/0.32.3) | 0.32.3 | `MIT OR Apache-2.0` |
| [gimli](https://crates.io/crates/gimli/0.33.0) | 0.33.0 | `MIT OR Apache-2.0` |
| [git2](https://crates.io/crates/git2/0.20.4) | 0.20.4 | `MIT OR Apache-2.0` |
| [glob](https://crates.io/crates/glob/0.3.4) | 0.3.4 | `MIT OR Apache-2.0` |
| [globset](https://crates.io/crates/globset/0.4.22) | 0.4.22 | `Unlicense OR MIT` |
| [globwalk](https://crates.io/crates/globwalk/0.8.1) | 0.8.1 | `MIT` |
| [gloo-timers](https://crates.io/crates/gloo-timers/0.3.0) | 0.3.0 | `MIT OR Apache-2.0` |
| [gloo-timers](https://crates.io/crates/gloo-timers/0.4.1) | 0.4.1 | `MIT OR Apache-2.0` |
| [glow](https://crates.io/crates/glow/0.16.0) | 0.16.0 | `MIT OR Apache-2.0 OR Zlib` |
| [gpu-alloc](https://crates.io/crates/gpu-alloc/0.6.2) | 0.6.2 | `MIT OR Apache-2.0` |
| [gpu-alloc-ash](https://crates.io/crates/gpu-alloc-ash/0.7.1) | 0.7.1 | `MIT OR Apache-2.0` |
| [gpu-alloc-types](https://crates.io/crates/gpu-alloc-types/0.3.1) | 0.3.1 | `MIT OR Apache-2.0` |
| [gpui](https://crates.io/crates/gpui/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui-component](https://crates.io/crates/gpui-component/0.5.1) | 0.5.1 | `Apache-2.0` |
| [gpui-component-macros](https://crates.io/crates/gpui-component-macros/0.5.1) | 0.5.1 | `Apache-2.0` |
| [gpui-macros](https://crates.io/crates/gpui-macros/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_collections](https://crates.io/crates/gpui_collections/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_derive_refineable](https://crates.io/crates/gpui_derive_refineable/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_http_client](https://crates.io/crates/gpui_http_client/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_media](https://crates.io/crates/gpui_media/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_perf](https://crates.io/crates/gpui_perf/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_refineable](https://crates.io/crates/gpui_refineable/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_semantic_version](https://crates.io/crates/gpui_semantic_version/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_sum_tree](https://crates.io/crates/gpui_sum_tree/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_util](https://crates.io/crates/gpui_util/0.2.2) | 0.2.2 | `Apache-2.0` |
| [gpui_util_macros](https://crates.io/crates/gpui_util_macros/0.2.2) | 0.2.2 | `Apache-2.0` |
| [grid](https://crates.io/crates/grid/0.18.0) | 0.18.0 | `MIT` |
| [group](https://crates.io/crates/group/0.14.0) | 0.14.0 | `MIT/Apache-2.0` |
| [h2](https://crates.io/crates/h2/0.4.21) | 0.4.21 | `MIT` |
| [half](https://crates.io/crates/half/2.7.1) | 2.7.1 | `MIT OR Apache-2.0` |
| [hashbrown](https://crates.io/crates/hashbrown/0.14.5) | 0.14.5 | `MIT OR Apache-2.0` |
| [hashbrown](https://crates.io/crates/hashbrown/0.15.5) | 0.15.5 | `MIT OR Apache-2.0` |
| [hashbrown](https://crates.io/crates/hashbrown/0.16.1) | 0.16.1 | `MIT OR Apache-2.0` |
| [hashbrown](https://crates.io/crates/hashbrown/0.17.2) | 0.17.2 | `MIT OR Apache-2.0` |
| [hashlink](https://crates.io/crates/hashlink/0.12.3) | 0.12.3 | `MIT OR Apache-2.0` |
| [heck](https://crates.io/crates/heck/0.4.1) | 0.4.1 | `MIT OR Apache-2.0` |
| [heck](https://crates.io/crates/heck/0.5.0) | 0.5.0 | `MIT OR Apache-2.0` |
| [hermit-abi](https://crates.io/crates/hermit-abi/0.5.3) | 0.5.3 | `MIT OR Apache-2.0` |
| [hex](https://crates.io/crates/hex/0.4.3) | 0.4.3 | `MIT OR Apache-2.0` |
| [hex-literal](https://crates.io/crates/hex-literal/1.1.0) | 1.1.0 | `MIT OR Apache-2.0` |
| [hexf-parse](https://crates.io/crates/hexf-parse/0.2.1) | 0.2.1 | `CC0-1.0` |
| [hidden-trait](https://crates.io/crates/hidden-trait/0.1.2) | 0.1.2 | `MIT` |
| [hkdf](https://crates.io/crates/hkdf/0.12.4) | 0.12.4 | `MIT OR Apache-2.0` |
| [hkdf](https://crates.io/crates/hkdf/0.13.0) | 0.13.0 | `MIT OR Apache-2.0` |
| [hmac](https://crates.io/crates/hmac/0.12.1) | 0.12.1 | `MIT OR Apache-2.0` |
| [hmac](https://crates.io/crates/hmac/0.13.0) | 0.13.0 | `MIT OR Apache-2.0` |
| [home](https://crates.io/crates/home/0.5.12) | 0.5.12 | `MIT OR Apache-2.0` |
| [hpke](https://crates.io/crates/hpke/0.15.3) | 0.15.3 | `MIT/Apache-2.0` |
| [html5ever](https://crates.io/crates/html5ever/0.27.0) | 0.27.0 | `MIT OR Apache-2.0` |
| [http](https://crates.io/crates/http/1.6.0) | 1.6.0 | `MIT OR Apache-2.0` |
| [http-body](https://crates.io/crates/http-body/1.1.0) | 1.1.0 | `MIT` |
| [http-body-util](https://crates.io/crates/http-body-util/0.1.5) | 0.1.5 | `MIT` |
| [httparse](https://crates.io/crates/httparse/1.10.1) | 1.10.1 | `MIT OR Apache-2.0` |
| [httpdate](https://crates.io/crates/httpdate/1.0.3) | 1.0.3 | `MIT OR Apache-2.0` |
| [hybrid-array](https://crates.io/crates/hybrid-array/0.4.15) | 0.4.15 | `MIT OR Apache-2.0` |
| [hyper](https://crates.io/crates/hyper/1.13.1) | 1.13.1 | `MIT` |
| [hyper-rustls](https://crates.io/crates/hyper-rustls/0.27.10) | 0.27.10 | `Apache-2.0 OR ISC OR MIT` |
| [hyper-util](https://crates.io/crates/hyper-util/0.1.21) | 0.1.21 | `MIT` |
| [iana-time-zone](https://crates.io/crates/iana-time-zone/0.1.65) | 0.1.65 | `MIT OR Apache-2.0` |
| [iana-time-zone-haiku](https://crates.io/crates/iana-time-zone-haiku/0.1.2) | 0.1.2 | `MIT OR Apache-2.0` |
| [icu_collections](https://crates.io/crates/icu_collections/2.4.0) | 2.4.0 | `Unicode-3.0` |
| [icu_locale_core](https://crates.io/crates/icu_locale_core/2.4.0) | 2.4.0 | `Unicode-3.0` |
| [icu_normalizer](https://crates.io/crates/icu_normalizer/2.4.0) | 2.4.0 | `Unicode-3.0` |
| [icu_normalizer_data](https://crates.io/crates/icu_normalizer_data/2.4.0) | 2.4.0 | `Unicode-3.0` |
| [icu_properties](https://crates.io/crates/icu_properties/2.4.0) | 2.4.0 | `Unicode-3.0` |
| [icu_properties_data](https://crates.io/crates/icu_properties_data/2.4.0) | 2.4.0 | `Unicode-3.0` |
| [icu_provider](https://crates.io/crates/icu_provider/2.4.0) | 2.4.0 | `Unicode-3.0` |
| [idna](https://crates.io/crates/idna/1.1.0) | 1.1.0 | `MIT OR Apache-2.0` |
| [idna_adapter](https://crates.io/crates/idna_adapter/1.2.2) | 1.2.2 | `Apache-2.0 OR MIT` |
| [ignore](https://crates.io/crates/ignore/0.4.35) | 0.4.35 | `Unlicense OR MIT` |
| [image](https://crates.io/crates/image/0.25.10) | 0.25.10 | `MIT OR Apache-2.0` |
| [image-webp](https://crates.io/crates/image-webp/0.2.5) | 0.2.5 | `MIT OR Apache-2.0` |
| [imagesize](https://crates.io/crates/imagesize/0.13.0) | 0.13.0 | `MIT` |
| [imgref](https://crates.io/crates/imgref/1.12.3) | 1.12.3 | `CC0-1.0 OR Apache-2.0` |
| [indexmap](https://crates.io/crates/indexmap/2.14.2) | 2.14.2 | `Apache-2.0 OR MIT` |
| [inotify](https://crates.io/crates/inotify/0.10.2) | 0.10.2 | `ISC` |
| [inotify-sys](https://crates.io/crates/inotify-sys/0.1.8) | 0.1.8 | `ISC` |
| [inout](https://crates.io/crates/inout/0.1.4) | 0.1.4 | `MIT OR Apache-2.0` |
| [inout](https://crates.io/crates/inout/0.2.6) | 0.2.6 | `MIT OR Apache-2.0` |
| [instant](https://crates.io/crates/instant/0.1.13) | 0.1.13 | `BSD-3-Clause` |
| [interpolate_name](https://crates.io/crates/interpolate_name/0.2.4) | 0.2.4 | `MIT` |
| [inventory](https://crates.io/crates/inventory/0.3.25) | 0.3.25 | `MIT OR Apache-2.0` |
| [io-surface](https://crates.io/crates/io-surface/0.16.1) | 0.16.1 | `MIT OR Apache-2.0` |
| [ipnet](https://crates.io/crates/ipnet/2.12.3) | 2.12.3 | `MIT OR Apache-2.0` |
| [is-docker](https://crates.io/crates/is-docker/0.2.0) | 0.2.0 | `MIT` |
| [is-wsl](https://crates.io/crates/is-wsl/0.4.0) | 0.4.0 | `MIT` |
| [itertools](https://crates.io/crates/itertools/0.11.0) | 0.11.0 | `MIT OR Apache-2.0` |
| [itertools](https://crates.io/crates/itertools/0.13.0) | 0.13.0 | `MIT OR Apache-2.0` |
| [itertools](https://crates.io/crates/itertools/0.14.0) | 0.14.0 | `MIT OR Apache-2.0` |
| [itoa](https://crates.io/crates/itoa/1.0.19) | 1.0.19 | `MIT OR Apache-2.0` |
| [jiff](https://crates.io/crates/jiff/1.1.0) | 1.1.0 | `Unlicense OR MIT` |
| [jiff-core](https://crates.io/crates/jiff-core/1.1.0) | 1.1.0 | `Unlicense OR MIT` |
| [jiff-static](https://crates.io/crates/jiff-static/1.1.0) | 1.1.0 | `Unlicense OR MIT` |
| [jobserver](https://crates.io/crates/jobserver/0.1.35) | 0.1.35 | `MIT OR Apache-2.0` |
| [js-sys](https://crates.io/crates/js-sys/0.3.107) | 0.3.107 | `MIT OR Apache-2.0` |
| [keccak](https://crates.io/crates/keccak/0.2.2) | 0.2.2 | `Apache-2.0 OR MIT` |
| [kem](https://crates.io/crates/kem/0.3.0) | 0.3.0 | `Apache-2.0 OR MIT` |
| [khronos-egl](https://crates.io/crates/khronos-egl/6.0.0) | 6.0.0 | `MIT/Apache-2.0` |
| [kqueue](https://crates.io/crates/kqueue/1.2.1) | 1.2.1 | `MIT` |
| [kqueue-sys](https://crates.io/crates/kqueue-sys/1.1.2) | 1.1.2 | `MIT` |
| [kurbo](https://crates.io/crates/kurbo/0.11.3) | 0.11.3 | `Apache-2.0 OR MIT` |
| [kv-log-macro](https://crates.io/crates/kv-log-macro/1.0.7) | 1.0.7 | `MIT OR Apache-2.0` |
| [lazy_static](https://crates.io/crates/lazy_static/1.5.1) | 1.5.1 | `MIT OR Apache-2.0` |
| [leak](https://crates.io/crates/leak/0.1.2) | 0.1.2 | `Apache-2.0 OR MIT` |
| [leaky-cow](https://crates.io/crates/leaky-cow/0.1.1) | 0.1.1 | `MIT / Apache-2.0` |
| [leb128fmt](https://crates.io/crates/leb128fmt/0.1.0) | 0.1.0 | `MIT OR Apache-2.0` |
| [lebe](https://crates.io/crates/lebe/0.5.3) | 0.5.3 | `BSD-3-Clause` |
| [libc](https://crates.io/crates/libc/0.2.191) | 0.2.191 | `MIT OR Apache-2.0` |
| [libfuzzer-sys](https://crates.io/crates/libfuzzer-sys/0.4.13) | 0.4.13 | `(MIT OR Apache-2.0) AND NCSA` |
| [libgit2-sys](https://crates.io/crates/libgit2-sys/0.18.9+1.9.8) | 0.18.9+1.9.8 | `MIT OR Apache-2.0` |
| [libloading](https://crates.io/crates/libloading/0.8.9) | 0.8.9 | `ISC` |
| [libm](https://crates.io/crates/libm/0.2.16) | 0.2.16 | `MIT` |
| [libredox](https://crates.io/crates/libredox/0.1.25) | 0.1.25 | `MIT` |
| [libsqlite3-sys](https://crates.io/crates/libsqlite3-sys/0.41.0) | 0.41.0 | `MIT` |
| [libz-sys](https://crates.io/crates/libz-sys/1.1.33) | 1.1.33 | `MIT OR Apache-2.0` |
| [linux-raw-sys](https://crates.io/crates/linux-raw-sys/0.4.15) | 0.4.15 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [linux-raw-sys](https://crates.io/crates/linux-raw-sys/0.12.1) | 0.12.1 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [litemap](https://crates.io/crates/litemap/0.8.3) | 0.8.3 | `Unicode-3.0` |
| [lock_api](https://crates.io/crates/lock_api/0.4.14) | 0.4.14 | `MIT OR Apache-2.0` |
| [log](https://crates.io/crates/log/0.4.35) | 0.4.35 | `MIT OR Apache-2.0` |
| [loop9](https://crates.io/crates/loop9/0.1.5) | 0.1.5 | `MIT` |
| [lru-slab](https://crates.io/crates/lru-slab/0.1.3) | 0.1.3 | `MIT OR Apache-2.0 OR Zlib` |
| [lsp-types](https://crates.io/crates/lsp-types/0.97.0) | 0.97.0 | `MIT` |
| [lyon](https://crates.io/crates/lyon/1.0.19) | 1.0.19 | `MIT OR Apache-2.0` |
| [lyon_algorithms](https://crates.io/crates/lyon_algorithms/1.0.22) | 1.0.22 | `MIT OR Apache-2.0` |
| [lyon_geom](https://crates.io/crates/lyon_geom/1.0.20) | 1.0.20 | `MIT OR Apache-2.0` |
| [lyon_path](https://crates.io/crates/lyon_path/1.0.19) | 1.0.19 | `MIT OR Apache-2.0` |
| [lyon_tessellation](https://crates.io/crates/lyon_tessellation/1.0.23) | 1.0.23 | `MIT OR Apache-2.0` |
| [mac](https://crates.io/crates/mac/0.1.1) | 0.1.1 | `MIT/Apache-2.0` |
| [mach2](https://crates.io/crates/mach2/0.6.0) | 0.6.0 | `BSD-2-Clause OR MIT OR Apache-2.0` |
| [malloc_buf](https://crates.io/crates/malloc_buf/0.0.6) | 0.0.6 | `MIT` |
| [markdown](https://crates.io/crates/markdown/1.0.0) | 1.0.0 | `MIT` |
| [markup5ever](https://crates.io/crates/markup5ever/0.12.1) | 0.12.1 | `MIT OR Apache-2.0` |
| [markup5ever_rcdom](https://crates.io/crates/markup5ever_rcdom/0.3.0) | 0.3.0 | `MIT OR Apache-2.0` |
| [maybe-rayon](https://crates.io/crates/maybe-rayon/0.1.1) | 0.1.1 | `MIT` |
| [md-5](https://crates.io/crates/md-5/0.10.6) | 0.10.6 | `MIT OR Apache-2.0` |
| [md5](https://crates.io/crates/md5/0.8.1) | 0.8.1 | `Apache-2.0 OR MIT` |
| [memchr](https://crates.io/crates/memchr/2.8.4) | 2.8.4 | `Unlicense OR MIT` |
| [memfd](https://crates.io/crates/memfd/0.6.6) | 0.6.6 | `MIT OR Apache-2.0` |
| [memmap2](https://crates.io/crates/memmap2/0.9.12) | 0.9.12 | `MIT OR Apache-2.0` |
| [memoffset](https://crates.io/crates/memoffset/0.9.1) | 0.9.1 | `MIT` |
| [metal](https://crates.io/crates/metal/0.29.0) | 0.29.0 | `MIT OR Apache-2.0` |
| [mime](https://crates.io/crates/mime/0.3.18) | 0.3.18 | `MIT OR Apache-2.0` |
| [mime_guess](https://crates.io/crates/mime_guess/2.0.5) | 2.0.5 | `MIT` |
| [minimal-lexical](https://crates.io/crates/minimal-lexical/0.2.1) | 0.2.1 | `MIT/Apache-2.0` |
| [miniz_oxide](https://crates.io/crates/miniz_oxide/0.8.9) | 0.8.9 | `MIT OR Zlib OR Apache-2.0` |
| [miniz_oxide](https://crates.io/crates/miniz_oxide/0.9.1) | 0.9.1 | `MIT OR Zlib OR Apache-2.0` |
| [mint](https://crates.io/crates/mint/0.5.9) | 0.5.9 | `MIT` |
| [mio](https://crates.io/crates/mio/1.2.5) | 1.2.5 | `MIT` |
| [miow](https://crates.io/crates/miow/0.6.1) | 0.6.1 | `MIT OR Apache-2.0` |
| [ml-dsa](https://crates.io/crates/ml-dsa/0.1.2) | 0.1.2 | `Apache-2.0 OR MIT` |
| [ml-kem](https://crates.io/crates/ml-kem/0.3.2) | 0.3.2 | `Apache-2.0 OR MIT` |
| [module-lattice](https://crates.io/crates/module-lattice/0.2.6) | 0.2.6 | `Apache-2.0 OR MIT` |
| [moxcms](https://crates.io/crates/moxcms/0.8.1) | 0.8.1 | `BSD-3-Clause OR Apache-2.0` |
| [multiversion](https://crates.io/crates/multiversion/0.8.1) | 0.8.1 | `MIT OR Apache-2.0` |
| [multiversion-macros](https://crates.io/crates/multiversion-macros/0.8.1) | 0.8.1 | `MIT OR Apache-2.0` |
| [multiversion_no_op](https://crates.io/crates/multiversion_no_op/1.0.0) | 1.0.0 | `Apache-2.0 OR MIT` |
| [naga](https://crates.io/crates/naga/25.0.1) | 25.0.1 | `MIT OR Apache-2.0` |
| [nanorand](https://crates.io/crates/nanorand/0.7.0) | 0.7.0 | `Zlib` |
| [new_debug_unreachable](https://crates.io/crates/new_debug_unreachable/1.0.6) | 1.0.6 | `MIT` |
| [nix](https://crates.io/crates/nix/0.28.0) | 0.28.0 | `MIT` |
| [nix](https://crates.io/crates/nix/0.29.0) | 0.29.0 | `MIT` |
| [nix](https://crates.io/crates/nix/0.31.4) | 0.31.4 | `MIT` |
| [nix](https://crates.io/crates/nix/0.32.0) | 0.32.0 | `MIT` |
| [no_std_io2](https://crates.io/crates/no_std_io2/0.9.4) | 0.9.4 | `Apache-2.0 OR MIT` |
| [nom](https://crates.io/crates/nom/7.1.3) | 7.1.3 | `MIT` |
| [nom](https://crates.io/crates/nom/8.0.0) | 8.0.0 | `MIT` |
| [noop_proc_macro](https://crates.io/crates/noop_proc_macro/0.3.0) | 0.3.0 | `MIT` |
| [normpath](https://crates.io/crates/normpath/1.5.2) | 1.5.2 | `MIT OR Apache-2.0` |
| [notify](https://crates.io/crates/notify/7.0.0) | 7.0.0 | `CC0-1.0` |
| [notify-types](https://crates.io/crates/notify-types/1.0.1) | 1.0.1 | `MIT OR Apache-2.0` |
| [ntapi](https://crates.io/crates/ntapi/0.4.3) | 0.4.3 | `Apache-2.0 OR MIT` |
| [num](https://crates.io/crates/num/0.4.3) | 0.4.3 | `MIT OR Apache-2.0` |
| [num-bigint](https://crates.io/crates/num-bigint/0.4.8) | 0.4.8 | `MIT OR Apache-2.0` |
| [num-bigint](https://crates.io/crates/num-bigint/0.5.1) | 0.5.1 | `MIT OR Apache-2.0` |
| [num-bigint-dig](https://crates.io/crates/num-bigint-dig/0.8.6) | 0.8.6 | `MIT/Apache-2.0` |
| [num-complex](https://crates.io/crates/num-complex/0.4.6) | 0.4.6 | `MIT OR Apache-2.0` |
| [num-derive](https://crates.io/crates/num-derive/0.4.2) | 0.4.2 | `MIT OR Apache-2.0` |
| [num-integer](https://crates.io/crates/num-integer/0.1.47) | 0.1.47 | `MIT OR Apache-2.0` |
| [num-iter](https://crates.io/crates/num-iter/0.1.46) | 0.1.46 | `MIT OR Apache-2.0` |
| [num-rational](https://crates.io/crates/num-rational/0.4.2) | 0.4.2 | `MIT OR Apache-2.0` |
| [num-traits](https://crates.io/crates/num-traits/0.2.19) | 0.2.19 | `MIT OR Apache-2.0` |
| [num_cpus](https://crates.io/crates/num_cpus/1.17.0) | 1.17.0 | `MIT OR Apache-2.0` |
| [objc](https://crates.io/crates/objc/0.2.7) | 0.2.7 | `MIT` |
| [objc-foundation](https://crates.io/crates/objc-foundation/0.1.1) | 0.1.1 | `MIT` |
| [objc2](https://crates.io/crates/objc2/0.6.5) | 0.6.5 | `MIT` |
| [objc2-app-kit](https://crates.io/crates/objc2-app-kit/0.3.2) | 0.3.2 | `Zlib OR Apache-2.0 OR MIT` |
| [objc2-core-foundation](https://crates.io/crates/objc2-core-foundation/0.3.2) | 0.3.2 | `Zlib OR Apache-2.0 OR MIT` |
| [objc2-encode](https://crates.io/crates/objc2-encode/4.1.0) | 4.1.0 | `MIT` |
| [objc2-foundation](https://crates.io/crates/objc2-foundation/0.3.2) | 0.3.2 | `MIT` |
| [objc2-metal](https://crates.io/crates/objc2-metal/0.3.2) | 0.3.2 | `Zlib OR Apache-2.0 OR MIT` |
| [objc2-quartz-core](https://crates.io/crates/objc2-quartz-core/0.3.2) | 0.3.2 | `Zlib OR Apache-2.0 OR MIT` |
| [objc2-ui-kit](https://crates.io/crates/objc2-ui-kit/0.3.2) | 0.3.2 | `Zlib OR Apache-2.0 OR MIT` |
| [objc2-user-notifications](https://crates.io/crates/objc2-user-notifications/0.3.2) | 0.3.2 | `Zlib OR Apache-2.0 OR MIT` |
| [objc_exception](https://crates.io/crates/objc_exception/0.1.2) | 0.1.2 | `MIT` |
| [objc_id](https://crates.io/crates/objc_id/0.1.1) | 0.1.1 | `MIT` |
| [object](https://crates.io/crates/object/0.37.3) | 0.37.3 | `Apache-2.0 OR MIT` |
| [object](https://crates.io/crates/object/0.39.1) | 0.39.1 | `Apache-2.0 OR MIT` |
| [object](https://crates.io/crates/object/0.40.0) | 0.40.0 | `Apache-2.0 OR MIT` |
| [once_cell](https://crates.io/crates/once_cell/1.21.4) | 1.21.4 | `MIT OR Apache-2.0` |
| [oo7](https://crates.io/crates/oo7/0.5.0) | 0.5.0 | `MIT` |
| [open](https://crates.io/crates/open/5.4.5) | 5.4.5 | `MIT` |
| [openssl-probe](https://crates.io/crates/openssl-probe/0.2.2) | 0.2.2 | `MIT OR Apache-2.0` |
| [option-ext](https://crates.io/crates/option-ext/0.2.0) | 0.2.0 | `MPL-2.0` |
| [ordered-stream](https://crates.io/crates/ordered-stream/0.2.0) | 0.2.0 | `MIT OR Apache-2.0` |
| [p256](https://crates.io/crates/p256/0.14.0) | 0.14.0 | `Apache-2.0 OR MIT` |
| [p384](https://crates.io/crates/p384/0.14.0) | 0.14.0 | `Apache-2.0 OR MIT` |
| [p521](https://crates.io/crates/p521/0.14.1) | 0.14.1 | `Apache-2.0 OR MIT` |
| [pageant](https://crates.io/crates/pageant/0.2.5) | 0.2.5 | `Apache-2.0` |
| [parking](https://crates.io/crates/parking/2.2.1) | 2.2.1 | `Apache-2.0 OR MIT` |
| [parking_lot](https://crates.io/crates/parking_lot/0.12.5) | 0.12.5 | `MIT OR Apache-2.0` |
| [parking_lot_core](https://crates.io/crates/parking_lot_core/0.9.12) | 0.9.12 | `MIT OR Apache-2.0` |
| [password-hash](https://crates.io/crates/password-hash/0.6.1) | 0.6.1 | `MIT OR Apache-2.0` |
| [paste](https://crates.io/crates/paste/1.0.15) | 1.0.15 | `MIT OR Apache-2.0` |
| [pastey](https://crates.io/crates/pastey/0.1.1) | 0.1.1 | `MIT OR Apache-2.0` |
| [pastey](https://crates.io/crates/pastey/0.2.3) | 0.2.3 | `MIT OR Apache-2.0` |
| [pathfinder_geometry](https://crates.io/crates/pathfinder_geometry/0.5.1) | 0.5.1 | `MIT/Apache-2.0` |
| [pathfinder_simd](https://crates.io/crates/pathfinder_simd/0.5.7) | 0.5.7 | `MIT OR Apache-2.0` |
| [pbkdf2](https://crates.io/crates/pbkdf2/0.12.2) | 0.12.2 | `MIT OR Apache-2.0` |
| [pbkdf2](https://crates.io/crates/pbkdf2/0.13.0) | 0.13.0 | `MIT OR Apache-2.0` |
| [pem-rfc7468](https://crates.io/crates/pem-rfc7468/1.0.0) | 1.0.0 | `Apache-2.0 OR MIT` |
| [percent-encoding](https://crates.io/crates/percent-encoding/2.3.2) | 2.3.2 | `MIT OR Apache-2.0` |
| [phc](https://crates.io/crates/phc/0.6.1) | 0.6.1 | `Apache-2.0 OR MIT` |
| [phf](https://crates.io/crates/phf/0.11.3) | 0.11.3 | `MIT` |
| [phf_codegen](https://crates.io/crates/phf_codegen/0.11.3) | 0.11.3 | `MIT` |
| [phf_generator](https://crates.io/crates/phf_generator/0.11.3) | 0.11.3 | `MIT` |
| [phf_shared](https://crates.io/crates/phf_shared/0.11.3) | 0.11.3 | `MIT` |
| [pico-args](https://crates.io/crates/pico-args/0.5.0) | 0.5.0 | `MIT` |
| [pin-project](https://crates.io/crates/pin-project/1.2.0) | 1.2.0 | `Apache-2.0 OR MIT` |
| [pin-project-internal](https://crates.io/crates/pin-project-internal/1.2.0) | 1.2.0 | `Apache-2.0 OR MIT` |
| [pin-project-lite](https://crates.io/crates/pin-project-lite/0.2.19) | 0.2.19 | `Apache-2.0 OR MIT` |
| [pin-utils](https://crates.io/crates/pin-utils/0.1.1) | 0.1.1 | `MIT OR Apache-2.0` |
| [piper](https://crates.io/crates/piper/0.2.5) | 0.2.5 | `MIT OR Apache-2.0` |
| [pkcs1](https://crates.io/crates/pkcs1/0.8.0) | 0.8.0 | `Apache-2.0 OR MIT` |
| [pkcs5](https://crates.io/crates/pkcs5/0.8.1) | 0.8.1 | `Apache-2.0 OR MIT` |
| [pkcs8](https://crates.io/crates/pkcs8/0.11.0) | 0.11.0 | `Apache-2.0 OR MIT` |
| [pkg-config](https://crates.io/crates/pkg-config/0.3.34) | 0.3.34 | `MIT OR Apache-2.0` |
| [png](https://crates.io/crates/png/0.17.16) | 0.17.16 | `MIT OR Apache-2.0` |
| [png](https://crates.io/crates/png/0.18.1) | 0.18.1 | `MIT OR Apache-2.0` |
| [polling](https://crates.io/crates/polling/3.12.0) | 3.12.0 | `Apache-2.0 OR MIT` |
| [pollster](https://crates.io/crates/pollster/0.2.5) | 0.2.5 | `Apache-2.0/MIT` |
| [poly1305](https://crates.io/crates/poly1305/0.9.1) | 0.9.1 | `Apache-2.0 OR MIT` |
| [polyval](https://crates.io/crates/polyval/0.7.3) | 0.7.3 | `Apache-2.0 OR MIT` |
| [portable-atomic](https://crates.io/crates/portable-atomic/1.13.0) | 1.13.0 | `Apache-2.0 OR MIT` |
| [portable-atomic-util](https://crates.io/crates/portable-atomic-util/0.2.8) | 0.2.8 | `Apache-2.0 OR MIT` |
| [portable-pty](https://crates.io/crates/portable-pty/0.9.0) | 0.9.0 | `MIT` |
| [postage](https://crates.io/crates/postage/0.5.0) | 0.5.0 | `MIT` |
| [postcard](https://crates.io/crates/postcard/1.2.0) | 1.2.0 | `MIT OR Apache-2.0` |
| [potential_utf](https://crates.io/crates/potential_utf/0.1.6) | 0.1.6 | `Unicode-3.0` |
| [ppv-lite86](https://crates.io/crates/ppv-lite86/0.2.21) | 0.2.21 | `MIT OR Apache-2.0` |
| [precomputed-hash](https://crates.io/crates/precomputed-hash/0.1.1) | 0.1.1 | `MIT` |
| [prettyplease](https://crates.io/crates/prettyplease/0.2.37) | 0.2.37 | `MIT OR Apache-2.0` |
| [primefield](https://crates.io/crates/primefield/0.14.0) | 0.14.0 | `Apache-2.0 OR MIT` |
| [primeorder](https://crates.io/crates/primeorder/0.14.0) | 0.14.0 | `Apache-2.0 OR MIT` |
| [proc-macro-crate](https://crates.io/crates/proc-macro-crate/3.5.0) | 3.5.0 | `MIT OR Apache-2.0` |
| [proc-macro-error-attr2](https://crates.io/crates/proc-macro-error-attr2/2.0.0) | 2.0.0 | `MIT OR Apache-2.0` |
| [proc-macro-error2](https://crates.io/crates/proc-macro-error2/2.0.1) | 2.0.1 | `MIT OR Apache-2.0` |
| [proc-macro2](https://crates.io/crates/proc-macro2/1.0.107) | 1.0.107 | `MIT OR Apache-2.0` |
| [profiling](https://crates.io/crates/profiling/1.0.18) | 1.0.18 | `MIT OR Apache-2.0` |
| [profiling-procmacros](https://crates.io/crates/profiling-procmacros/1.0.18) | 1.0.18 | `MIT OR Apache-2.0` |
| [psm](https://crates.io/crates/psm/0.1.32) | 0.1.32 | `MIT OR Apache-2.0` |
| [pulley-interpreter](https://crates.io/crates/pulley-interpreter/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [pulley-macros](https://crates.io/crates/pulley-macros/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [pxfm](https://crates.io/crates/pxfm/0.1.30) | 0.1.30 | `BSD-3-Clause OR Apache-2.0` |
| [qoi](https://crates.io/crates/qoi/0.4.1) | 0.4.1 | `MIT/Apache-2.0` |
| [quick-error](https://crates.io/crates/quick-error/2.0.1) | 2.0.1 | `MIT/Apache-2.0` |
| [quick-xml](https://crates.io/crates/quick-xml/0.41.0) | 0.41.0 | `MIT` |
| [quinn](https://crates.io/crates/quinn/0.11.12) | 0.11.12 | `MIT OR Apache-2.0` |
| [quinn-proto](https://crates.io/crates/quinn-proto/0.11.19) | 0.11.19 | `MIT OR Apache-2.0` |
| [quinn-udp](https://crates.io/crates/quinn-udp/0.5.16) | 0.5.16 | `MIT OR Apache-2.0` |
| [quote](https://crates.io/crates/quote/1.0.47) | 1.0.47 | `MIT OR Apache-2.0` |
| [r-efi](https://crates.io/crates/r-efi/5.3.0) | 5.3.0 | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` |
| [r-efi](https://crates.io/crates/r-efi/7.2.0) | 7.2.0 | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` |
| [rand](https://crates.io/crates/rand/0.8.8) | 0.8.8 | `MIT OR Apache-2.0` |
| [rand](https://crates.io/crates/rand/0.9.5) | 0.9.5 | `MIT OR Apache-2.0` |
| [rand](https://crates.io/crates/rand/0.10.4) | 0.10.4 | `MIT OR Apache-2.0` |
| [rand_chacha](https://crates.io/crates/rand_chacha/0.3.1) | 0.3.1 | `MIT OR Apache-2.0` |
| [rand_chacha](https://crates.io/crates/rand_chacha/0.9.0) | 0.9.0 | `MIT OR Apache-2.0` |
| [rand_chacha](https://crates.io/crates/rand_chacha/0.10.0) | 0.10.0 | `MIT OR Apache-2.0` |
| [rand_core](https://crates.io/crates/rand_core/0.6.4) | 0.6.4 | `MIT OR Apache-2.0` |
| [rand_core](https://crates.io/crates/rand_core/0.9.5) | 0.9.5 | `MIT OR Apache-2.0` |
| [rand_core](https://crates.io/crates/rand_core/0.10.1) | 0.10.1 | `MIT OR Apache-2.0` |
| [rand_pcg](https://crates.io/crates/rand_pcg/0.10.3) | 0.10.3 | `MIT OR Apache-2.0` |
| [rangemap](https://crates.io/crates/rangemap/1.9.0) | 1.9.0 | `MIT/Apache-2.0` |
| [rav1e](https://crates.io/crates/rav1e/0.8.1) | 0.8.1 | `BSD-2-Clause` |
| [ravif](https://crates.io/crates/ravif/0.13.0) | 0.13.0 | `BSD-3-Clause` |
| [raw-window-handle](https://crates.io/crates/raw-window-handle/0.6.2) | 0.6.2 | `MIT OR Apache-2.0 OR Zlib` |
| [raw-window-metal](https://crates.io/crates/raw-window-metal/0.4.0) | 0.4.0 | `MIT OR Apache-2.0` |
| [rayon](https://crates.io/crates/rayon/1.12.0) | 1.12.0 | `MIT OR Apache-2.0` |
| [rayon-core](https://crates.io/crates/rayon-core/1.13.0) | 1.13.0 | `MIT OR Apache-2.0` |
| [read-fonts](https://crates.io/crates/read-fonts/0.41.0) | 0.41.0 | `MIT OR Apache-2.0` |
| [redox_syscall](https://crates.io/crates/redox_syscall/0.2.16) | 0.2.16 | `MIT` |
| [redox_syscall](https://crates.io/crates/redox_syscall/0.5.18) | 0.5.18 | `MIT` |
| [redox_users](https://crates.io/crates/redox_users/0.4.6) | 0.4.6 | `MIT` |
| [ref-cast](https://crates.io/crates/ref-cast/1.0.27) | 1.0.27 | `MIT OR Apache-2.0` |
| [ref-cast-impl](https://crates.io/crates/ref-cast-impl/1.0.27) | 1.0.27 | `MIT OR Apache-2.0` |
| [regalloc2](https://crates.io/crates/regalloc2/0.15.4) | 0.15.4 | `Apache-2.0 WITH LLVM-exception` |
| [regex](https://crates.io/crates/regex/1.13.2) | 1.13.2 | `MIT OR Apache-2.0` |
| [regex-automata](https://crates.io/crates/regex-automata/0.4.19) | 0.4.19 | `MIT OR Apache-2.0` |
| [regex-syntax](https://crates.io/crates/regex-syntax/0.8.12) | 0.8.12 | `MIT OR Apache-2.0` |
| [reqwest](https://crates.io/crates/reqwest/0.12.28) | 0.12.28 | `MIT OR Apache-2.0` |
| [resvg](https://crates.io/crates/resvg/0.45.1) | 0.45.1 | `Apache-2.0 OR MIT` |
| [rfc6979](https://crates.io/crates/rfc6979/0.6.0) | 0.6.0 | `Apache-2.0 OR MIT` |
| [rgb](https://crates.io/crates/rgb/0.8.53) | 0.8.53 | `MIT` |
| [ring](https://crates.io/crates/ring/0.17.14) | 0.17.14 | `Apache-2.0 AND ISC` |
| [rmcp](https://crates.io/crates/rmcp/3.13.0) | 3.13.0 | `Apache-2.0` |
| [ropey](https://crates.io/crates/ropey/2.0.0-beta.1) | 2.0.0-beta.1 | `MIT OR Apache-2.0` |
| [roxmltree](https://crates.io/crates/roxmltree/0.20.0) | 0.20.0 | `MIT OR Apache-2.0` |
| [roxmltree](https://crates.io/crates/roxmltree/0.21.2) | 0.21.2 | `MIT OR Apache-2.0` |
| [rsa](https://crates.io/crates/rsa/0.10.0) | 0.10.0 | `MIT OR Apache-2.0` |
| [rsqlite-vfs](https://crates.io/crates/rsqlite-vfs/0.2.0) | 0.2.0 | `MIT` |
| [rusqlite](https://crates.io/crates/rusqlite/0.44.0) | 0.44.0 | `MIT` |
| [russh](https://crates.io/crates/russh/0.66.1) | 0.66.1 | `Apache-2.0` |
| [russh-cryptovec](https://crates.io/crates/russh-cryptovec/0.66.0) | 0.66.0 | `Apache-2.0` |
| [russh-sftp](https://crates.io/crates/russh-sftp/4.0.0) | 4.0.0 | `Apache-2.0` |
| [russh-util](https://crates.io/crates/russh-util/0.66.0) | 0.66.0 | `Apache-2.0` |
| [rust-embed](https://crates.io/crates/rust-embed/8.14.0) | 8.14.0 | `MIT` |
| [rust-embed-impl](https://crates.io/crates/rust-embed-impl/8.14.0) | 8.14.0 | `MIT` |
| [rust-embed-utils](https://crates.io/crates/rust-embed-utils/8.14.0) | 8.14.0 | `MIT` |
| [rust-i18n](https://crates.io/crates/rust-i18n/3.1.5) | 3.1.5 | `MIT` |
| [rust-i18n-macro](https://crates.io/crates/rust-i18n-macro/3.1.5) | 3.1.5 | `MIT` |
| [rust-i18n-support](https://crates.io/crates/rust-i18n-support/3.1.5) | 3.1.5 | `MIT` |
| [rustc-demangle](https://crates.io/crates/rustc-demangle/0.1.28) | 0.1.28 | `MIT/Apache-2.0` |
| [rustc-hash](https://crates.io/crates/rustc-hash/1.1.0) | 1.1.0 | `Apache-2.0/MIT` |
| [rustc-hash](https://crates.io/crates/rustc-hash/2.1.4) | 2.1.4 | `Apache-2.0 OR MIT` |
| [rustc_version](https://crates.io/crates/rustc_version/0.4.1) | 0.4.1 | `MIT OR Apache-2.0` |
| [rustix](https://crates.io/crates/rustix/0.38.44) | 0.38.44 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [rustix](https://crates.io/crates/rustix/1.1.6) | 1.1.6 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [rustix-openpty](https://crates.io/crates/rustix-openpty/0.2.0) | 0.2.0 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [rustls](https://crates.io/crates/rustls/0.23.48) | 0.23.48 | `Apache-2.0 OR ISC OR MIT` |
| [rustls-native-certs](https://crates.io/crates/rustls-native-certs/0.8.5) | 0.8.5 | `Apache-2.0 OR ISC OR MIT` |
| [rustls-pemfile](https://crates.io/crates/rustls-pemfile/2.2.0) | 2.2.0 | `Apache-2.0 OR ISC OR MIT` |
| [rustls-pki-types](https://crates.io/crates/rustls-pki-types/1.16.0) | 1.16.0 | `MIT OR Apache-2.0` |
| [rustls-webpki](https://crates.io/crates/rustls-webpki/0.103.17) | 0.103.17 | `ISC` |
| [rustversion](https://crates.io/crates/rustversion/1.0.23) | 1.0.23 | `MIT OR Apache-2.0` |
| [rustybuzz](https://crates.io/crates/rustybuzz/0.14.1) | 0.14.1 | `MIT` |
| [rustybuzz](https://crates.io/crates/rustybuzz/0.20.1) | 0.20.1 | `MIT` |
| [ryu](https://crates.io/crates/ryu/1.0.23) | 1.0.23 | `Apache-2.0 OR BSL-1.0` |
| [salsa20](https://crates.io/crates/salsa20/0.11.0) | 0.11.0 | `MIT OR Apache-2.0` |
| [same-file](https://crates.io/crates/same-file/1.0.6) | 1.0.6 | `Unlicense/MIT` |
| [schannel](https://crates.io/crates/schannel/0.1.31) | 0.1.31 | `MIT` |
| [schemars](https://crates.io/crates/schemars/1.2.3) | 1.2.3 | `MIT` |
| [schemars_derive](https://crates.io/crates/schemars_derive/1.2.3) | 1.2.3 | `MIT` |
| [scoped-tls](https://crates.io/crates/scoped-tls/1.0.1) | 1.0.1 | `MIT/Apache-2.0` |
| [scopeguard](https://crates.io/crates/scopeguard/1.2.0) | 1.2.0 | `MIT OR Apache-2.0` |
| [screencapturekit](https://crates.io/crates/screencapturekit/0.2.8) | 0.2.8 | `MIT OR Apache-2.0` |
| [screencapturekit-sys](https://crates.io/crates/screencapturekit-sys/0.2.8) | 0.2.8 | `MIT OR Apache-2.0` |
| [scrypt](https://crates.io/crates/scrypt/0.12.0) | 0.12.0 | `MIT OR Apache-2.0` |
| [seahash](https://crates.io/crates/seahash/4.1.0) | 4.1.0 | `MIT` |
| [sec1](https://crates.io/crates/sec1/0.8.1) | 0.8.1 | `Apache-2.0 OR MIT` |
| [security-framework](https://crates.io/crates/security-framework/3.7.0) | 3.7.0 | `MIT OR Apache-2.0` |
| [security-framework-sys](https://crates.io/crates/security-framework-sys/2.17.0) | 2.17.0 | `MIT OR Apache-2.0` |
| [self_cell](https://crates.io/crates/self_cell/1.3.0) | 1.3.0 | `Apache-2.0 OR GPL-2.0-only` |
| [semver](https://crates.io/crates/semver/1.0.28) | 1.0.28 | `MIT OR Apache-2.0` |
| [serde](https://crates.io/crates/serde/1.0.230) | 1.0.230 | `MIT OR Apache-2.0` |
| [serde_bytes](https://crates.io/crates/serde_bytes/0.11.19) | 0.11.19 | `MIT OR Apache-2.0` |
| [serde_core](https://crates.io/crates/serde_core/1.0.230) | 1.0.230 | `MIT OR Apache-2.0` |
| [serde_derive](https://crates.io/crates/serde_derive/1.0.230) | 1.0.230 | `MIT OR Apache-2.0` |
| [serde_derive_internals](https://crates.io/crates/serde_derive_internals/0.30.0) | 0.30.0 | `MIT OR Apache-2.0` |
| [serde_fmt](https://crates.io/crates/serde_fmt/1.1.0) | 1.1.0 | `Apache-2.0 OR MIT` |
| [serde_json](https://crates.io/crates/serde_json/1.0.157) | 1.0.157 | `MIT OR Apache-2.0` |
| [serde_json_lenient](https://crates.io/crates/serde_json_lenient/0.2.4) | 0.2.4 | `MIT/Apache-2.0` |
| [serde_repr](https://crates.io/crates/serde_repr/0.1.21) | 0.1.21 | `MIT OR Apache-2.0` |
| [serde_spanned](https://crates.io/crates/serde_spanned/0.6.9) | 0.6.9 | `MIT OR Apache-2.0` |
| [serde_spanned](https://crates.io/crates/serde_spanned/1.1.3) | 1.1.3 | `MIT OR Apache-2.0` |
| [serde_urlencoded](https://crates.io/crates/serde_urlencoded/0.7.1) | 0.7.1 | `MIT/Apache-2.0` |
| [serde_yaml](https://crates.io/crates/serde_yaml/0.9.34+deprecated) | 0.9.34+deprecated | `MIT OR Apache-2.0` |
| [serdect](https://crates.io/crates/serdect/0.4.3) | 0.4.3 | `Apache-2.0 OR MIT` |
| [serial2](https://crates.io/crates/serial2/0.2.40) | 0.2.40 | `BSD-2-Clause OR Apache-2.0` |
| [sha1](https://crates.io/crates/sha1/0.11.0) | 0.11.0 | `MIT OR Apache-2.0` |
| [sha1_smol](https://crates.io/crates/sha1_smol/1.0.1) | 1.0.1 | `BSD-3-Clause` |
| [sha2](https://crates.io/crates/sha2/0.10.9) | 0.10.9 | `MIT OR Apache-2.0` |
| [sha2](https://crates.io/crates/sha2/0.11.3) | 0.11.3 | `MIT OR Apache-2.0` |
| [sha3](https://crates.io/crates/sha3/0.11.0) | 0.11.0 | `MIT OR Apache-2.0` |
| [sha3](https://crates.io/crates/sha3/0.12.0) | 0.12.0 | `MIT OR Apache-2.0` |
| [shake](https://crates.io/crates/shake/0.1.0) | 0.1.0 | `MIT OR Apache-2.0` |
| [shared_library](https://crates.io/crates/shared_library/0.1.9) | 0.1.9 | `Apache-2.0/MIT` |
| [shell-words](https://crates.io/crates/shell-words/1.1.1) | 1.1.1 | `MIT/Apache-2.0` |
| [shlex](https://crates.io/crates/shlex/1.3.0) | 1.3.0 | `MIT OR Apache-2.0` |
| [shlex](https://crates.io/crates/shlex/2.0.1) | 2.0.1 | `MIT OR Apache-2.0` |
| [signal-hook](https://crates.io/crates/signal-hook/0.4.6) | 0.4.6 | `MIT OR Apache-2.0` |
| [signal-hook-registry](https://crates.io/crates/signal-hook-registry/1.4.9) | 1.4.9 | `MIT OR Apache-2.0` |
| [signature](https://crates.io/crates/signature/3.0.0) | 3.0.0 | `Apache-2.0 OR MIT` |
| [simd-adler32](https://crates.io/crates/simd-adler32/0.3.10) | 0.3.10 | `MIT` |
| [simd_helpers](https://crates.io/crates/simd_helpers/0.1.1) | 0.1.1 | `MIT` |
| [simdutf8](https://crates.io/crates/simdutf8/0.1.5) | 0.1.5 | `MIT OR Apache-2.0` |
| [simplecss](https://crates.io/crates/simplecss/0.2.2) | 0.2.2 | `Apache-2.0 OR MIT` |
| [siphasher](https://crates.io/crates/siphasher/1.0.4) | 1.0.4 | `MIT OR Apache-2.0` |
| [skrifa](https://crates.io/crates/skrifa/0.44.0) | 0.44.0 | `MIT OR Apache-2.0` |
| [slab](https://crates.io/crates/slab/0.4.12) | 0.4.12 | `MIT` |
| [slotmap](https://crates.io/crates/slotmap/1.1.1) | 1.1.1 | `Zlib` |
| [smallvec](https://crates.io/crates/smallvec/1.16.6) | 1.16.6 | `MIT OR Apache-2.0` |
| [smol](https://crates.io/crates/smol/2.0.2) | 2.0.2 | `Apache-2.0 OR MIT` |
| [smol_str](https://crates.io/crates/smol_str/0.2.2) | 0.2.2 | `MIT OR Apache-2.0` |
| [sntrup-kem](https://crates.io/crates/sntrup-kem/0.1.0-rc.0) | 0.1.0-rc.0 | `MIT OR Apache-2.0` |
| [socket2](https://crates.io/crates/socket2/0.6.5) | 0.6.5 | `MIT OR Apache-2.0` |
| [spin](https://crates.io/crates/spin/0.9.9) | 0.9.9 | `MIT` |
| [spirv](https://crates.io/crates/spirv/0.3.0+sdk-1.3.268.0) | 0.3.0+sdk-1.3.268.0 | `Apache-2.0` |
| [spki](https://crates.io/crates/spki/0.8.1) | 0.8.1 | `Apache-2.0 OR MIT` |
| [sponge-cursor](https://crates.io/crates/sponge-cursor/0.1.0) | 0.1.0 | `MIT OR Apache-2.0` |
| [sqlite-wasm-rs](https://crates.io/crates/sqlite-wasm-rs/0.7.0) | 0.7.0 | `MIT` |
| [sse-stream](https://crates.io/crates/sse-stream/0.2.6) | 0.2.6 | `MIT OR Apache-2.0` |
| [ssh-cipher](https://crates.io/crates/ssh-cipher/0.4.0-rc.0) | 0.4.0-rc.0 | `Apache-2.0 OR MIT` |
| [ssh-encoding](https://crates.io/crates/ssh-encoding/0.4.0-rc.2) | 0.4.0-rc.2 | `Apache-2.0 OR MIT` |
| [ssh-key](https://crates.io/crates/ssh-key/0.7.0-rc.13) | 0.7.0-rc.13 | `Apache-2.0 OR MIT` |
| [stable_deref_trait](https://crates.io/crates/stable_deref_trait/1.2.1) | 1.2.1 | `MIT OR Apache-2.0` |
| [stacker](https://crates.io/crates/stacker/0.1.25) | 0.1.25 | `MIT OR Apache-2.0` |
| [stacksafe](https://crates.io/crates/stacksafe/0.1.4) | 0.1.4 | `Apache-2.0` |
| [stacksafe-macro](https://crates.io/crates/stacksafe-macro/0.1.4) | 0.1.4 | `Apache-2.0` |
| [static_assertions](https://crates.io/crates/static_assertions/1.1.0) | 1.1.0 | `MIT OR Apache-2.0` |
| [str_indices](https://crates.io/crates/str_indices/0.4.4) | 0.4.4 | `MIT OR Apache-2.0` |
| [streaming-iterator](https://crates.io/crates/streaming-iterator/0.1.9) | 0.1.9 | `MIT OR Apache-2.0` |
| [strict-num](https://crates.io/crates/strict-num/0.1.1) | 0.1.1 | `MIT` |
| [string_cache](https://crates.io/crates/string_cache/0.8.9) | 0.8.9 | `MIT OR Apache-2.0` |
| [string_cache_codegen](https://crates.io/crates/string_cache_codegen/0.5.4) | 0.5.4 | `MIT OR Apache-2.0` |
| [strum](https://crates.io/crates/strum/0.26.3) | 0.26.3 | `MIT` |
| [strum](https://crates.io/crates/strum/0.27.2) | 0.27.2 | `MIT` |
| [strum_macros](https://crates.io/crates/strum_macros/0.26.4) | 0.26.4 | `MIT` |
| [strum_macros](https://crates.io/crates/strum_macros/0.27.2) | 0.27.2 | `MIT` |
| [subtle](https://crates.io/crates/subtle/2.6.1) | 2.6.1 | `BSD-3-Clause` |
| [sval](https://crates.io/crates/sval/2.22.0) | 2.22.0 | `Apache-2.0 OR MIT` |
| [sval_buffer](https://crates.io/crates/sval_buffer/2.22.0) | 2.22.0 | `Apache-2.0 OR MIT` |
| [sval_dynamic](https://crates.io/crates/sval_dynamic/2.22.0) | 2.22.0 | `Apache-2.0 OR MIT` |
| [sval_fmt](https://crates.io/crates/sval_fmt/2.22.0) | 2.22.0 | `Apache-2.0 OR MIT` |
| [sval_json](https://crates.io/crates/sval_json/2.22.0) | 2.22.0 | `Apache-2.0 OR MIT` |
| [sval_nested](https://crates.io/crates/sval_nested/2.22.0) | 2.22.0 | `Apache-2.0 OR MIT` |
| [sval_ref](https://crates.io/crates/sval_ref/2.22.0) | 2.22.0 | `Apache-2.0 OR MIT` |
| [sval_serde](https://crates.io/crates/sval_serde/2.22.0) | 2.22.0 | `Apache-2.0 OR MIT` |
| [svg_fmt](https://crates.io/crates/svg_fmt/0.4.5) | 0.4.5 | `MIT/Apache-2.0` |
| [svgtypes](https://crates.io/crates/svgtypes/0.15.3) | 0.15.3 | `Apache-2.0 OR MIT` |
| [swash](https://crates.io/crates/swash/0.2.10) | 0.2.10 | `Apache-2.0 OR MIT` |
| [syn](https://crates.io/crates/syn/1.0.109) | 1.0.109 | `MIT OR Apache-2.0` |
| [syn](https://crates.io/crates/syn/2.0.119) | 2.0.119 | `MIT OR Apache-2.0` |
| [syn](https://crates.io/crates/syn/3.0.10) | 3.0.10 | `MIT OR Apache-2.0` |
| [sync_wrapper](https://crates.io/crates/sync_wrapper/1.0.3) | 1.0.3 | `Apache-2.0` |
| [synstructure](https://crates.io/crates/synstructure/0.14.0) | 0.14.0 | `MIT` |
| [sys-locale](https://crates.io/crates/sys-locale/0.3.2) | 0.3.2 | `MIT OR Apache-2.0` |
| [sysinfo](https://crates.io/crates/sysinfo/0.31.4) | 0.31.4 | `MIT` |
| [system-configuration](https://crates.io/crates/system-configuration/0.6.1) | 0.6.1 | `MIT OR Apache-2.0` |
| [system-configuration-sys](https://crates.io/crates/system-configuration-sys/0.6.0) | 0.6.0 | `MIT OR Apache-2.0` |
| [taffy](https://crates.io/crates/taffy/0.9.0) | 0.9.0 | `MIT` |
| [take-until](https://crates.io/crates/take-until/0.2.0) | 0.2.0 | `MIT` |
| [tao-core-video-sys](https://crates.io/crates/tao-core-video-sys/0.2.0) | 0.2.0 | `MIT` |
| [target-features](https://crates.io/crates/target-features/0.1.6) | 0.1.6 | `MIT OR Apache-2.0` |
| [target-lexicon](https://crates.io/crates/target-lexicon/0.13.6) | 0.13.6 | `Apache-2.0 WITH LLVM-exception` |
| [tempfile](https://crates.io/crates/tempfile/3.27.0) | 3.27.0 | `MIT OR Apache-2.0` |
| [tendril](https://crates.io/crates/tendril/0.4.3) | 0.4.3 | `MIT/Apache-2.0` |
| [termcolor](https://crates.io/crates/termcolor/1.4.1) | 1.4.1 | `Unlicense OR MIT` |
| [thiserror](https://crates.io/crates/thiserror/1.0.69) | 1.0.69 | `MIT OR Apache-2.0` |
| [thiserror](https://crates.io/crates/thiserror/2.0.21) | 2.0.21 | `MIT OR Apache-2.0` |
| [thiserror-impl](https://crates.io/crates/thiserror-impl/1.0.69) | 1.0.69 | `MIT OR Apache-2.0` |
| [thiserror-impl](https://crates.io/crates/thiserror-impl/2.0.21) | 2.0.21 | `MIT OR Apache-2.0` |
| [tiff](https://crates.io/crates/tiff/0.11.3) | 0.11.3 | `MIT` |
| [tiny-keccak](https://crates.io/crates/tiny-keccak/2.0.2) | 2.0.2 | `CC0-1.0` |
| [tiny-skia](https://crates.io/crates/tiny-skia/0.11.4) | 0.11.4 | `BSD-3-Clause` |
| [tiny-skia-path](https://crates.io/crates/tiny-skia-path/0.11.4) | 0.11.4 | `BSD-3-Clause` |
| [tinystr](https://crates.io/crates/tinystr/0.8.5) | 0.8.5 | `Unicode-3.0` |
| [tinyvec](https://crates.io/crates/tinyvec/1.13.3) | 1.13.3 | `Zlib OR Apache-2.0 OR MIT` |
| [tokio](https://crates.io/crates/tokio/1.54.1) | 1.54.1 | `MIT` |
| [tokio-macros](https://crates.io/crates/tokio-macros/2.7.2) | 2.7.2 | `MIT` |
| [tokio-rustls](https://crates.io/crates/tokio-rustls/0.26.6) | 0.26.6 | `MIT OR Apache-2.0` |
| [tokio-socks](https://crates.io/crates/tokio-socks/0.5.3) | 0.5.3 | `MIT` |
| [tokio-stream](https://crates.io/crates/tokio-stream/0.1.19) | 0.1.19 | `MIT` |
| [tokio-util](https://crates.io/crates/tokio-util/0.7.20) | 0.7.20 | `MIT` |
| [toml](https://crates.io/crates/toml/0.8.23) | 0.8.23 | `MIT OR Apache-2.0` |
| [toml](https://crates.io/crates/toml/1.2.3+spec-1.1.0) | 1.2.3+spec-1.1.0 | `MIT OR Apache-2.0` |
| [toml_datetime](https://crates.io/crates/toml_datetime/0.6.11) | 0.6.11 | `MIT OR Apache-2.0` |
| [toml_datetime](https://crates.io/crates/toml_datetime/1.1.3+spec-1.1.0) | 1.1.3+spec-1.1.0 | `MIT OR Apache-2.0` |
| [toml_edit](https://crates.io/crates/toml_edit/0.22.27) | 0.22.27 | `MIT OR Apache-2.0` |
| [toml_edit](https://crates.io/crates/toml_edit/0.25.21+spec-1.1.0) | 0.25.21+spec-1.1.0 | `MIT OR Apache-2.0` |
| [toml_parser](https://crates.io/crates/toml_parser/1.1.7+spec-1.1.0) | 1.1.7+spec-1.1.0 | `MIT OR Apache-2.0` |
| [toml_write](https://crates.io/crates/toml_write/0.1.2) | 0.1.2 | `MIT OR Apache-2.0` |
| [toml_writer](https://crates.io/crates/toml_writer/1.2.0+spec-1.1.0) | 1.2.0+spec-1.1.0 | `MIT OR Apache-2.0` |
| [tower](https://crates.io/crates/tower/0.5.3) | 0.5.3 | `MIT` |
| [tower-http](https://crates.io/crates/tower-http/0.6.11) | 0.6.11 | `MIT` |
| [tower-layer](https://crates.io/crates/tower-layer/0.3.3) | 0.3.3 | `MIT` |
| [tower-service](https://crates.io/crates/tower-service/0.3.3) | 0.3.3 | `MIT` |
| [tracing](https://crates.io/crates/tracing/0.1.44) | 0.1.44 | `MIT` |
| [tracing-attributes](https://crates.io/crates/tracing-attributes/0.1.31) | 0.1.31 | `MIT` |
| [tracing-core](https://crates.io/crates/tracing-core/0.1.36) | 0.1.36 | `MIT` |
| [tree-sitter](https://crates.io/crates/tree-sitter/0.25.10) | 0.25.10 | `MIT` |
| [tree-sitter-bash](https://crates.io/crates/tree-sitter-bash/0.25.1) | 0.25.1 | `MIT` |
| [tree-sitter-json](https://crates.io/crates/tree-sitter-json/0.24.8) | 0.24.8 | `MIT` |
| [tree-sitter-language](https://crates.io/crates/tree-sitter-language/0.1.9) | 0.1.9 | `MIT` |
| [triomphe](https://crates.io/crates/triomphe/0.1.17) | 0.1.17 | `MIT OR Apache-2.0` |
| [try-lock](https://crates.io/crates/try-lock/0.2.5) | 0.2.5 | `MIT` |
| [ttf-parser](https://crates.io/crates/ttf-parser/0.20.0) | 0.20.0 | `MIT OR Apache-2.0` |
| [ttf-parser](https://crates.io/crates/ttf-parser/0.21.1) | 0.21.1 | `MIT OR Apache-2.0` |
| [ttf-parser](https://crates.io/crates/ttf-parser/0.25.1) | 0.25.1 | `MIT OR Apache-2.0` |
| [typeid](https://crates.io/crates/typeid/1.0.3) | 1.0.3 | `MIT OR Apache-2.0` |
| [typenum](https://crates.io/crates/typenum/1.20.1) | 1.20.1 | `MIT OR Apache-2.0` |
| [uds_windows](https://crates.io/crates/uds_windows/1.2.1) | 1.2.1 | `MIT` |
| [unicase](https://crates.io/crates/unicase/2.10.0) | 2.10.0 | `MIT OR Apache-2.0` |
| [unicode-bidi](https://crates.io/crates/unicode-bidi/0.3.18) | 0.3.18 | `MIT OR Apache-2.0` |
| [unicode-bidi-mirroring](https://crates.io/crates/unicode-bidi-mirroring/0.2.0) | 0.2.0 | `MIT/Apache-2.0` |
| [unicode-bidi-mirroring](https://crates.io/crates/unicode-bidi-mirroring/0.4.0) | 0.4.0 | `MIT/Apache-2.0` |
| [unicode-ccc](https://crates.io/crates/unicode-ccc/0.2.0) | 0.2.0 | `MIT/Apache-2.0` |
| [unicode-ccc](https://crates.io/crates/unicode-ccc/0.4.0) | 0.4.0 | `MIT/Apache-2.0` |
| [unicode-general-category](https://crates.io/crates/unicode-general-category/1.1.0) | 1.1.0 | `Apache-2.0` |
| [unicode-id](https://crates.io/crates/unicode-id/0.3.7) | 0.3.7 | `MIT OR Apache-2.0` |
| [unicode-ident](https://crates.io/crates/unicode-ident/1.0.27) | 1.0.27 | `(MIT OR Apache-2.0) AND Unicode-3.0` |
| [unicode-linebreak](https://crates.io/crates/unicode-linebreak/0.1.5) | 0.1.5 | `Apache-2.0` |
| [unicode-normalization](https://crates.io/crates/unicode-normalization/0.1.26) | 0.1.26 | `(MIT OR Apache-2.0) AND Unicode-3.0` |
| [unicode-properties](https://crates.io/crates/unicode-properties/0.1.5) | 0.1.5 | `(MIT OR Apache-2.0) AND Unicode-3.0` |
| [unicode-script](https://crates.io/crates/unicode-script/0.5.9) | 0.5.9 | `MIT OR Apache-2.0` |
| [unicode-segmentation](https://crates.io/crates/unicode-segmentation/1.14.0) | 1.14.0 | `MIT OR Apache-2.0` |
| [unicode-vo](https://crates.io/crates/unicode-vo/0.1.0) | 0.1.0 | `MIT/Apache-2.0` |
| [unicode-width](https://crates.io/crates/unicode-width/0.2.3) | 0.2.3 | `MIT OR Apache-2.0` |
| [universal-hash](https://crates.io/crates/universal-hash/0.6.1) | 0.6.1 | `MIT OR Apache-2.0` |
| [unsafe-libyaml](https://crates.io/crates/unsafe-libyaml/0.2.11) | 0.2.11 | `MIT` |
| [untrusted](https://crates.io/crates/untrusted/0.9.0) | 0.9.0 | `ISC` |
| [url](https://crates.io/crates/url/2.5.9) | 2.5.9 | `MIT OR Apache-2.0` |
| [usvg](https://crates.io/crates/usvg/0.45.1) | 0.45.1 | `Apache-2.0 OR MIT` |
| [utf-8](https://crates.io/crates/utf-8/0.7.6) | 0.7.6 | `MIT OR Apache-2.0` |
| [utf8_iter](https://crates.io/crates/utf8_iter/1.1.0) | 1.1.0 | `Apache-2.0 OR MIT` |
| [utf_types](https://crates.io/crates/utf_types/1.0.0) | 1.0.0 | `Apache-2.0 OR MIT` |
| [uuid](https://crates.io/crates/uuid/1.29.3) | 1.29.3 | `Apache-2.0 OR MIT` |
| [v_frame](https://crates.io/crates/v_frame/0.3.9) | 0.3.9 | `BSD-2-Clause` |
| [value-bag](https://crates.io/crates/value-bag/1.14.1) | 1.14.1 | `Apache-2.0 OR MIT` |
| [value-bag-serde1](https://crates.io/crates/value-bag-serde1/1.14.1) | 1.14.1 | `Apache-2.0 OR MIT` |
| [value-bag-sval2](https://crates.io/crates/value-bag-sval2/1.14.1) | 1.14.1 | `Apache-2.0 OR MIT` |
| [vcpkg](https://crates.io/crates/vcpkg/0.2.15) | 0.2.15 | `MIT/Apache-2.0` |
| [version_check](https://crates.io/crates/version_check/0.9.5) | 0.9.5 | `MIT/Apache-2.0` |
| [vswhom](https://crates.io/crates/vswhom/0.1.0) | 0.1.0 | `MIT` |
| [vswhom-sys](https://crates.io/crates/vswhom-sys/0.1.3) | 0.1.3 | `MIT` |
| [vte](https://crates.io/crates/vte/0.15.0) | 0.15.0 | `Apache-2.0 OR MIT` |
| [waker-fn](https://crates.io/crates/waker-fn/1.2.0) | 1.2.0 | `Apache-2.0 OR MIT` |
| [walkdir](https://crates.io/crates/walkdir/2.5.1) | 2.5.1 | `Unlicense/MIT` |
| [want](https://crates.io/crates/want/0.3.2) | 0.3.2 | `MIT` |
| [wasi](https://crates.io/crates/wasi/0.11.1+wasi-snapshot-preview1) | 0.11.1+wasi-snapshot-preview1 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [wasip2](https://crates.io/crates/wasip2/1.0.4+wasi-0.2.12) | 1.0.4+wasi-0.2.12 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [wasm-bindgen](https://crates.io/crates/wasm-bindgen/0.2.130) | 0.2.130 | `MIT OR Apache-2.0` |
| [wasm-bindgen-futures](https://crates.io/crates/wasm-bindgen-futures/0.4.80) | 0.4.80 | `MIT OR Apache-2.0` |
| [wasm-bindgen-macro](https://crates.io/crates/wasm-bindgen-macro/0.2.130) | 0.2.130 | `MIT OR Apache-2.0` |
| [wasm-bindgen-macro-support](https://crates.io/crates/wasm-bindgen-macro-support/0.2.130) | 0.2.130 | `MIT OR Apache-2.0` |
| [wasm-bindgen-shared](https://crates.io/crates/wasm-bindgen-shared/0.2.130) | 0.2.130 | `MIT OR Apache-2.0` |
| [wasm-encoder](https://crates.io/crates/wasm-encoder/0.264.0) | 0.264.0 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [wasm-streams](https://crates.io/crates/wasm-streams/0.4.2) | 0.4.2 | `MIT OR Apache-2.0` |
| [wasmparser](https://crates.io/crates/wasmparser/0.264.0) | 0.264.0 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [wasmprinter](https://crates.io/crates/wasmprinter/0.264.0) | 0.264.0 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [wasmtime](https://crates.io/crates/wasmtime/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wasmtime-environ](https://crates.io/crates/wasmtime-environ/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wasmtime-internal-component-util](https://crates.io/crates/wasmtime-internal-component-util/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wasmtime-internal-core](https://crates.io/crates/wasmtime-internal-core/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wasmtime-internal-cranelift](https://crates.io/crates/wasmtime-internal-cranelift/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wasmtime-internal-fiber](https://crates.io/crates/wasmtime-internal-fiber/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wasmtime-internal-jit-debug](https://crates.io/crates/wasmtime-internal-jit-debug/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wasmtime-internal-jit-icache-coherence](https://crates.io/crates/wasmtime-internal-jit-icache-coherence/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wasmtime-internal-unwinder](https://crates.io/crates/wasmtime-internal-unwinder/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wasmtime-internal-versioned-export-macros](https://crates.io/crates/wasmtime-internal-versioned-export-macros/52.0.1) | 52.0.1 | `Apache-2.0 WITH LLVM-exception` |
| [wayland-backend](https://crates.io/crates/wayland-backend/0.3.17) | 0.3.17 | `MIT` |
| [wayland-client](https://crates.io/crates/wayland-client/0.31.15) | 0.31.15 | `MIT` |
| [wayland-cursor](https://crates.io/crates/wayland-cursor/0.31.14) | 0.31.14 | `MIT` |
| [wayland-protocols](https://crates.io/crates/wayland-protocols/0.31.2) | 0.31.2 | `MIT` |
| [wayland-protocols](https://crates.io/crates/wayland-protocols/0.32.13) | 0.32.13 | `MIT` |
| [wayland-protocols-plasma](https://crates.io/crates/wayland-protocols-plasma/0.2.0) | 0.2.0 | `MIT` |
| [wayland-scanner](https://crates.io/crates/wayland-scanner/0.31.11) | 0.31.11 | `MIT` |
| [wayland-sys](https://crates.io/crates/wayland-sys/0.31.11) | 0.31.11 | `MIT` |
| [web-sys](https://crates.io/crates/web-sys/0.3.107) | 0.3.107 | `MIT OR Apache-2.0` |
| [web-time](https://crates.io/crates/web-time/1.1.0) | 1.1.0 | `MIT OR Apache-2.0` |
| [webpki-roots](https://crates.io/crates/webpki-roots/1.0.12) | 1.0.12 | `CDLA-Permissive-2.0` |
| [weezl](https://crates.io/crates/weezl/0.1.12) | 0.1.12 | `MIT OR Apache-2.0` |
| [which](https://crates.io/crates/which/6.0.3) | 6.0.3 | `MIT` |
| [winapi](https://crates.io/crates/winapi/0.3.9) | 0.3.9 | `MIT/Apache-2.0` |
| [winapi-i686-pc-windows-gnu](https://crates.io/crates/winapi-i686-pc-windows-gnu/0.4.0) | 0.4.0 | `MIT/Apache-2.0` |
| [winapi-util](https://crates.io/crates/winapi-util/0.1.11) | 0.1.11 | `Unlicense OR MIT` |
| [winapi-x86_64-pc-windows-gnu](https://crates.io/crates/winapi-x86_64-pc-windows-gnu/0.4.0) | 0.4.0 | `MIT/Apache-2.0` |
| [windows](https://crates.io/crates/windows/0.57.0) | 0.57.0 | `MIT OR Apache-2.0` |
| [windows](https://crates.io/crates/windows/0.61.3) | 0.61.3 | `MIT OR Apache-2.0` |
| [windows](https://crates.io/crates/windows/0.62.2) | 0.62.2 | `MIT OR Apache-2.0` |
| [windows-capture](https://crates.io/crates/windows-capture/1.5.0) | 1.5.0 | `MIT` |
| [windows-collections](https://crates.io/crates/windows-collections/0.2.0) | 0.2.0 | `MIT OR Apache-2.0` |
| [windows-collections](https://crates.io/crates/windows-collections/0.3.2) | 0.3.2 | `MIT OR Apache-2.0` |
| [windows-core](https://crates.io/crates/windows-core/0.57.0) | 0.57.0 | `MIT OR Apache-2.0` |
| [windows-core](https://crates.io/crates/windows-core/0.61.2) | 0.61.2 | `MIT OR Apache-2.0` |
| [windows-core](https://crates.io/crates/windows-core/0.62.2) | 0.62.2 | `MIT OR Apache-2.0` |
| [windows-future](https://crates.io/crates/windows-future/0.2.1) | 0.2.1 | `MIT OR Apache-2.0` |
| [windows-future](https://crates.io/crates/windows-future/0.3.2) | 0.3.2 | `MIT OR Apache-2.0` |
| [windows-implement](https://crates.io/crates/windows-implement/0.57.0) | 0.57.0 | `MIT OR Apache-2.0` |
| [windows-implement](https://crates.io/crates/windows-implement/0.60.2) | 0.60.2 | `MIT OR Apache-2.0` |
| [windows-interface](https://crates.io/crates/windows-interface/0.57.0) | 0.57.0 | `MIT OR Apache-2.0` |
| [windows-interface](https://crates.io/crates/windows-interface/0.59.3) | 0.59.3 | `MIT OR Apache-2.0` |
| [windows-link](https://crates.io/crates/windows-link/0.1.3) | 0.1.3 | `MIT OR Apache-2.0` |
| [windows-link](https://crates.io/crates/windows-link/0.2.1) | 0.2.1 | `MIT OR Apache-2.0` |
| [windows-link](https://crates.io/crates/windows-link/0.101.0) | 0.101.0 | `MIT OR Apache-2.0` |
| [windows-numerics](https://crates.io/crates/windows-numerics/0.2.0) | 0.2.0 | `MIT OR Apache-2.0` |
| [windows-numerics](https://crates.io/crates/windows-numerics/0.3.1) | 0.3.1 | `MIT OR Apache-2.0` |
| [windows-registry](https://crates.io/crates/windows-registry/0.4.0) | 0.4.0 | `MIT OR Apache-2.0` |
| [windows-registry](https://crates.io/crates/windows-registry/0.5.3) | 0.5.3 | `MIT OR Apache-2.0` |
| [windows-result](https://crates.io/crates/windows-result/0.1.2) | 0.1.2 | `MIT OR Apache-2.0` |
| [windows-result](https://crates.io/crates/windows-result/0.3.4) | 0.3.4 | `MIT OR Apache-2.0` |
| [windows-result](https://crates.io/crates/windows-result/0.4.1) | 0.4.1 | `MIT OR Apache-2.0` |
| [windows-strings](https://crates.io/crates/windows-strings/0.3.1) | 0.3.1 | `MIT OR Apache-2.0` |
| [windows-strings](https://crates.io/crates/windows-strings/0.4.2) | 0.4.2 | `MIT OR Apache-2.0` |
| [windows-strings](https://crates.io/crates/windows-strings/0.5.1) | 0.5.1 | `MIT OR Apache-2.0` |
| [windows-sys](https://crates.io/crates/windows-sys/0.48.0) | 0.48.0 | `MIT OR Apache-2.0` |
| [windows-sys](https://crates.io/crates/windows-sys/0.52.0) | 0.52.0 | `MIT OR Apache-2.0` |
| [windows-sys](https://crates.io/crates/windows-sys/0.59.0) | 0.59.0 | `MIT OR Apache-2.0` |
| [windows-sys](https://crates.io/crates/windows-sys/0.61.2) | 0.61.2 | `MIT OR Apache-2.0` |
| [windows-sys](https://crates.io/crates/windows-sys/0.101.0) | 0.101.0 | `MIT OR Apache-2.0` |
| [windows-targets](https://crates.io/crates/windows-targets/0.48.5) | 0.48.5 | `MIT OR Apache-2.0` |
| [windows-targets](https://crates.io/crates/windows-targets/0.52.6) | 0.52.6 | `MIT OR Apache-2.0` |
| [windows-targets](https://crates.io/crates/windows-targets/0.53.5) | 0.53.5 | `MIT OR Apache-2.0` |
| [windows-threading](https://crates.io/crates/windows-threading/0.1.0) | 0.1.0 | `MIT OR Apache-2.0` |
| [windows-threading](https://crates.io/crates/windows-threading/0.2.1) | 0.2.1 | `MIT OR Apache-2.0` |
| [windows_aarch64_gnullvm](https://crates.io/crates/windows_aarch64_gnullvm/0.48.5) | 0.48.5 | `MIT OR Apache-2.0` |
| [windows_aarch64_gnullvm](https://crates.io/crates/windows_aarch64_gnullvm/0.52.6) | 0.52.6 | `MIT OR Apache-2.0` |
| [windows_aarch64_gnullvm](https://crates.io/crates/windows_aarch64_gnullvm/0.53.1) | 0.53.1 | `MIT OR Apache-2.0` |
| [windows_aarch64_msvc](https://crates.io/crates/windows_aarch64_msvc/0.48.5) | 0.48.5 | `MIT OR Apache-2.0` |
| [windows_aarch64_msvc](https://crates.io/crates/windows_aarch64_msvc/0.52.6) | 0.52.6 | `MIT OR Apache-2.0` |
| [windows_aarch64_msvc](https://crates.io/crates/windows_aarch64_msvc/0.53.1) | 0.53.1 | `MIT OR Apache-2.0` |
| [windows_i686_gnu](https://crates.io/crates/windows_i686_gnu/0.48.5) | 0.48.5 | `MIT OR Apache-2.0` |
| [windows_i686_gnu](https://crates.io/crates/windows_i686_gnu/0.52.6) | 0.52.6 | `MIT OR Apache-2.0` |
| [windows_i686_gnu](https://crates.io/crates/windows_i686_gnu/0.53.1) | 0.53.1 | `MIT OR Apache-2.0` |
| [windows_i686_gnullvm](https://crates.io/crates/windows_i686_gnullvm/0.52.6) | 0.52.6 | `MIT OR Apache-2.0` |
| [windows_i686_gnullvm](https://crates.io/crates/windows_i686_gnullvm/0.53.1) | 0.53.1 | `MIT OR Apache-2.0` |
| [windows_i686_msvc](https://crates.io/crates/windows_i686_msvc/0.48.5) | 0.48.5 | `MIT OR Apache-2.0` |
| [windows_i686_msvc](https://crates.io/crates/windows_i686_msvc/0.52.6) | 0.52.6 | `MIT OR Apache-2.0` |
| [windows_i686_msvc](https://crates.io/crates/windows_i686_msvc/0.53.1) | 0.53.1 | `MIT OR Apache-2.0` |
| [windows_x86_64_gnu](https://crates.io/crates/windows_x86_64_gnu/0.48.5) | 0.48.5 | `MIT OR Apache-2.0` |
| [windows_x86_64_gnu](https://crates.io/crates/windows_x86_64_gnu/0.52.6) | 0.52.6 | `MIT OR Apache-2.0` |
| [windows_x86_64_gnu](https://crates.io/crates/windows_x86_64_gnu/0.53.1) | 0.53.1 | `MIT OR Apache-2.0` |
| [windows_x86_64_gnullvm](https://crates.io/crates/windows_x86_64_gnullvm/0.48.5) | 0.48.5 | `MIT OR Apache-2.0` |
| [windows_x86_64_gnullvm](https://crates.io/crates/windows_x86_64_gnullvm/0.52.6) | 0.52.6 | `MIT OR Apache-2.0` |
| [windows_x86_64_gnullvm](https://crates.io/crates/windows_x86_64_gnullvm/0.53.1) | 0.53.1 | `MIT OR Apache-2.0` |
| [windows_x86_64_msvc](https://crates.io/crates/windows_x86_64_msvc/0.48.5) | 0.48.5 | `MIT OR Apache-2.0` |
| [windows_x86_64_msvc](https://crates.io/crates/windows_x86_64_msvc/0.52.6) | 0.52.6 | `MIT OR Apache-2.0` |
| [windows_x86_64_msvc](https://crates.io/crates/windows_x86_64_msvc/0.53.1) | 0.53.1 | `MIT OR Apache-2.0` |
| [winnow](https://crates.io/crates/winnow/0.7.15) | 0.7.15 | `MIT` |
| [winnow](https://crates.io/crates/winnow/1.0.5) | 1.0.5 | `MIT` |
| [winreg](https://crates.io/crates/winreg/0.10.1) | 0.10.1 | `MIT` |
| [winreg](https://crates.io/crates/winreg/0.56.0) | 0.56.0 | `MIT` |
| [winsafe](https://crates.io/crates/winsafe/0.0.19) | 0.0.19 | `MIT` |
| [wio](https://crates.io/crates/wio/0.2.2) | 0.2.2 | `MIT/Apache-2.0` |
| [wit-bindgen](https://crates.io/crates/wit-bindgen/0.57.1) | 0.57.1 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` |
| [wnaf](https://crates.io/crates/wnaf/0.14.1) | 0.14.1 | `Apache-2.0 OR MIT` |
| [workspace-hack](https://crates.io/crates/workspace-hack/0.1.0) | 0.1.0 | `CC0-1.0` |
| [writeable](https://crates.io/crates/writeable/0.6.4) | 0.6.4 | `Unicode-3.0` |
| [x11](https://crates.io/crates/x11/2.21.0) | 2.21.0 | `MIT` |
| [x11-clipboard](https://crates.io/crates/x11-clipboard/0.9.3) | 0.9.3 | `MIT` |
| [x11rb](https://crates.io/crates/x11rb/0.13.2) | 0.13.2 | `MIT OR Apache-2.0` |
| [x11rb-protocol](https://crates.io/crates/x11rb-protocol/0.13.2) | 0.13.2 | `MIT OR Apache-2.0` |
| [x25519-dalek](https://crates.io/crates/x25519-dalek/3.0.0) | 3.0.0 | `BSD-3-Clause` |
| [xattr](https://crates.io/crates/xattr/1.7.0) | 1.7.0 | `MIT OR Apache-2.0` |
| [xcb](https://crates.io/crates/xcb/1.7.1) | 1.7.1 | `MIT` |
| [xcursor](https://crates.io/crates/xcursor/0.3.12) | 0.3.12 | `MIT` |
| [xim-ctext](https://crates.io/crates/xim-ctext/0.3.0) | 0.3.0 | `MIT` |
| [xim-parser](https://crates.io/crates/xim-parser/0.2.2) | 0.2.2 | `MIT` |
| [xkbcommon](https://crates.io/crates/xkbcommon/0.8.0) | 0.8.0 | `MIT` |
| [xkeysym](https://crates.io/crates/xkeysym/0.2.1) | 0.2.1 | `MIT OR Apache-2.0 OR Zlib` |
| [xml5ever](https://crates.io/crates/xml5ever/0.18.1) | 0.18.1 | `MIT OR Apache-2.0` |
| [xmlwriter](https://crates.io/crates/xmlwriter/0.1.0) | 0.1.0 | `MIT` |
| [y4m](https://crates.io/crates/y4m/0.8.0) | 0.8.0 | `MIT` |
| [yazi](https://crates.io/crates/yazi/0.2.2) | 0.2.2 | `Apache-2.0 OR MIT` |
| [yeslogic-fontconfig-sys](https://crates.io/crates/yeslogic-fontconfig-sys/6.0.2) | 6.0.2 | `MIT` |
| [yoke](https://crates.io/crates/yoke/0.8.4) | 0.8.4 | `Unicode-3.0` |
| [yoke-derive](https://crates.io/crates/yoke-derive/0.8.4) | 0.8.4 | `Unicode-3.0` |
| [zbus](https://crates.io/crates/zbus/5.19.2) | 5.19.2 | `MIT` |
| [zbus_macros](https://crates.io/crates/zbus_macros/5.19.2) | 5.19.2 | `MIT` |
| [zbus_names](https://crates.io/crates/zbus_names/4.3.5) | 4.3.5 | `MIT` |
| [zcheapstr](https://crates.io/crates/zcheapstr/1.4.0) | 1.4.0 | `MIT` |
| [zed-async-tar](https://crates.io/crates/zed-async-tar/0.5.0-zed) | 0.5.0-zed | `MIT/Apache-2.0` |
| [zed-font-kit](https://crates.io/crates/zed-font-kit/0.14.1-zed) | 0.14.1-zed | `MIT OR Apache-2.0` |
| [zed-reqwest](https://crates.io/crates/zed-reqwest/0.12.15-zed) | 0.12.15-zed | `MIT OR Apache-2.0` |
| [zed-scap](https://crates.io/crates/zed-scap/0.0.8-zed) | 0.0.8-zed | `MIT` |
| [zed-sum-tree](https://crates.io/crates/zed-sum-tree/0.2.0) | 0.2.0 | `Apache-2.0` |
| [zed-xim](https://crates.io/crates/zed-xim/0.4.0-zed) | 0.4.0-zed | `MIT` |
| [zeno](https://crates.io/crates/zeno/0.3.3) | 0.3.3 | `Apache-2.0 OR MIT` |
| [zerocopy](https://crates.io/crates/zerocopy/0.8.66) | 0.8.66 | `BSD-2-Clause OR Apache-2.0 OR MIT` |
| [zerocopy-derive](https://crates.io/crates/zerocopy-derive/0.8.66) | 0.8.66 | `BSD-2-Clause OR Apache-2.0 OR MIT` |
| [zerofrom](https://crates.io/crates/zerofrom/0.1.8) | 0.1.8 | `Unicode-3.0` |
| [zerofrom-derive](https://crates.io/crates/zerofrom-derive/0.1.8) | 0.1.8 | `Unicode-3.0` |
| [zeroize](https://crates.io/crates/zeroize/1.9.2) | 1.9.2 | `Apache-2.0 OR MIT` |
| [zeroize_derive](https://crates.io/crates/zeroize_derive/1.5.0) | 1.5.0 | `Apache-2.0 OR MIT` |
| [zerotrie](https://crates.io/crates/zerotrie/0.2.5) | 0.2.5 | `Unicode-3.0` |
| [zerovec](https://crates.io/crates/zerovec/0.11.9) | 0.11.9 | `Unicode-3.0` |
| [zerovec-derive](https://crates.io/crates/zerovec-derive/0.11.7) | 0.11.7 | `Unicode-3.0` |
| [zlib-rs](https://crates.io/crates/zlib-rs/0.6.9) | 0.6.9 | `Zlib` |
| [zmij](https://crates.io/crates/zmij/1.0.23) | 1.0.23 | `MIT` |
| [zune-core](https://crates.io/crates/zune-core/0.5.4) | 0.5.4 | `MIT OR Apache-2.0 OR Zlib` |
| [zune-inflate](https://crates.io/crates/zune-inflate/0.2.54) | 0.2.54 | `MIT OR Apache-2.0 OR Zlib` |
| [zune-jpeg](https://crates.io/crates/zune-jpeg/0.5.15) | 0.5.15 | `MIT OR Apache-2.0 OR Zlib` |
| [zvariant](https://crates.io/crates/zvariant/5.15.2) | 5.15.2 | `MIT` |
| [zvariant_derive](https://crates.io/crates/zvariant_derive/5.15.1) | 5.15.1 | `MIT` |
| [zvariant_utils](https://crates.io/crates/zvariant_utils/4.2.1) | 4.2.1 | `MIT` |
