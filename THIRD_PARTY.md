# Third-party components / Üçüncü taraf bileşenler

Core X V2 Fan itself is MIT licensed (see `LICENSE`). It includes the work
listed below. Uygulamanın kendisi MIT lisanslıdır; aşağıdaki bileşenleri içerir.

This file is a summary. The full license texts and copyright notices, including
those of the Rust standard library, are in `THIRD_PARTY_LICENSES.txt`. Bu dosya
özettir; lisans metinlerinin tamamı `THIRD_PARTY_LICENSES.txt` dosyasındadır.

## Pattern Monster (background patterns / arka plan desenleri)

- Used in / kullanıldığı yer: `ui/desenler.json`, `tasarim/desenler.json`
- Source / kaynak: <https://pattern.monster>,
  <https://github.com/catchspider2002/svelte-svg-patterns>
- License / lisans: MIT

```
MIT License

Copyright (c) 2020 - 2023 pattern.monster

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
```

## Saira (font / yazı tipi)

- Used in / kullanıldığı yer: `ui/yazi/Saira-Variable.ttf`
- Source / kaynak: <https://github.com/Omnibus-Type/Saira>
- License / lisans: SIL Open Font License 1.1 (also in `ui/yazi/OFL.txt`)

```
Copyright 2020 The Saira Project Authors (https://github.com/Omnibus-Type/Saira)


This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
https://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded, 
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```

## Microsoft Edge WebView2

The window is drawn by the Microsoft Edge WebView2 Runtime, which is part of
Windows 11 and is not shipped with the app. The `webview2-com-sys` crate links
the small WebView2 loader library from Microsoft's WebView2 SDK into the exe;
that library has its own BSD-style license from Microsoft
([Microsoft.Web.WebView2](https://www.nuget.org/packages/Microsoft.Web.WebView2)
package); the text is in `THIRD_PARTY_LICENSES.txt`.

## GPU drivers / ekran kartı sürücüleri

GPU readings come from libraries installed by the graphics driver
(`atiadlxx.dll` for AMD, `nvml.dll` for NVIDIA). They are loaded at run time and
are not shipped with the app.

## Installer / kurulum programı

The installer is built with [NSIS](https://nsis.sourceforge.io) (zlib/libpng
license) and the template and helper plugin of [Tauri](https://tauri.app)
(MIT or Apache-2.0).

## Rust crates

176 crates are linked into the Windows x64 build. Names and license expressions
come from `cargo metadata` / `cargo tree` and the versions from `Cargo.lock`
(2026-12-21). Where a license expression offers a choice, MIT is used if
available. The license texts and copyright notices of all of them are in
`THIRD_PARTY_LICENSES.txt`.

| License | Count | Crates |
|---|---|---|
| MIT OR Apache-2.0 | 98 | anyhow 1.0.105, base64 0.23.1, bitflags 2.13.2, cfg-if 1.0.5, chacha20 0.10.2, cookie 0.18.4, cpufeatures 0.3.2, crc32fast 1.5.6, crossbeam-channel 0.5.17, crossbeam-utils 0.8.23, deranged 0.5.9, dirs 7.0.0, dirs-sys 0.5.0, erased-serde 0.4.12, fdeflate 0.3.7, flate2 1.1.11, form_urlencoded 1.2.3, getrandom 0.3.4, getrandom 0.4.4, glob 0.3.4, hashbrown 0.17.2, http 1.6.0, idna 1.1.0, image 0.25.10, itoa 1.0.19, json-patch 5.0.0, jsonptr 0.8.2, keyboard-types 0.8.3, libc 0.2.192, lock_api 0.4.14, log 0.4.35, mime 0.3.18, notify-rust 4.19.0, num-conv 0.2.2, num-traits 0.2.19, nvml-wrapper 0.13.0, nvml-wrapper-sys 0.10.0, parking_lot 0.12.5, parking_lot_core 0.9.12, percent-encoding 2.3.2, png 0.18.1, powerfmt 0.2.1, rand 0.10.5, rand_core 0.10.1, regex 1.13.2, regex-automata 0.4.19, regex-syntax 0.8.12, scopeguard 1.2.0, semver 1.0.28, serde 1.0.230, serde-untagged 0.1.9, serde_core 1.0.230, serde_json 1.0.157, serde_spanned 1.1.3, serde_with 3.25.0, serialize-to-javascript 0.1.2, siphasher 1.0.5, smallvec 1.16.7, socket2 0.6.7, stable_deref_trait 1.2.1, static_assertions 1.1.0, tauri-winrt-notification 0.8.1, thiserror 1.0.69, thiserror 2.0.21, time 0.3.55, time-core 0.1.9, toml 1.2.3, toml_datetime 1.1.3, toml_parser 1.1.7, toml_writer 1.2.0, tray-icon 0.27.0, typeid 1.0.3, unicode-segmentation 1.14.0, url 2.5.9, web-time 1.1.0, winapi 0.3.9, windows 0.61.3, windows 0.62.2, windows-collections 0.2.0, windows-collections 0.3.2, windows-core 0.61.2, windows-core 0.62.2, windows-future 0.2.1, windows-future 0.3.2, windows-link 0.1.3, windows-link 0.101.0, windows-link 0.2.1, windows-numerics 0.2.0, windows-numerics 0.3.1, windows-result 0.3.4, windows-result 0.4.1, windows-strings 0.4.2, windows-strings 0.5.1, windows-sys 0.101.0, windows-sys 0.61.2, windows-threading 0.1.0, windows-threading 0.2.1, windows-version 0.1.7 |
| Apache-2.0 OR MIT | 21 | ctor 1.0.15, equivalent 1.0.3, fnv 1.0.7, idna_adapter 1.2.2, indexmap 2.15.0, muda 0.22.3, ntapi 0.4.3, pin-project-lite 0.2.19, tauri 2.13.1, tauri-plugin-dialog 2.9.0, tauri-plugin-fs 2.8.0, tauri-plugin-notification 2.8.1, tauri-plugin-single-instance 2.5.5, tauri-runtime 2.13.1, tauri-runtime-wry 2.14.0, tauri-utils 2.11.1, utf8_iter 1.1.0, utf_types 1.0.0, uuid 1.29.3, window-vibrancy 0.8.1, wry 0.58.2 |
| MIT | 20 | bytes 1.12.2, cfb 0.14.0, hidapi 2.6.7, infer 0.22.0, mio 1.2.6, phf 0.14.0, phf_shared 0.14.0, plist 1.10.5, quick-xml 0.42.0, rfd 0.18.0, simd-adler32 0.3.10, sysinfo 0.37.2, tokio 1.54.2, tracing 0.1.45, tracing-core 0.1.37, urlpattern 0.6.0, webview2-com 0.39.1, webview2-com-sys 0.39.1, winnow 1.0.5, zmij 1.0.23 |
| Unicode-3.0 | 15 | icu_collections 2.4.0, icu_locale_core 2.4.0, icu_normalizer 2.4.0, icu_normalizer_data 2.4.0, icu_properties 2.4.0, icu_properties_data 2.4.0, icu_provider 2.4.0, litemap 0.8.3, potential_utf 0.1.6, tinystr 0.8.5, writeable 0.6.4, yoke 0.8.4, zerofrom 0.1.8, zerotrie 0.2.5, zerovec 0.11.9 |
| Unlicense OR MIT | 6 | aho-corasick 1.1.5, byteorder-lite 0.1.0, memchr 2.8.4, same-file 1.0.6, walkdir 2.5.1, winapi-util 0.1.11 |
| BSD-3-Clause | 2 | alloc-no-stdlib 3.0.0, alloc-stdlib 0.3.0 |
| BSD-3-Clause OR Apache-2.0 | 2 | moxcms 0.8.2, pxfm 0.2.2 |
| MIT OR Zlib OR Apache-2.0 | 2 | miniz_oxide 0.8.9, miniz_oxide 0.9.1 |
| 0BSD OR MIT OR Apache-2.0 | 1 | adler2 2.0.1 |
| Apache-2.0 | 1 | tao 0.38.0 |
| Apache-2.0 AND MIT | 1 | dpi 0.1.2 |
| BSD-3-Clause AND MIT | 1 | brotli 9.1.6 |
| BSD-3-Clause OR MIT | 1 | brotli-decompressor 6.4.2 |
| CC0-1.0 OR MIT-0 OR Apache-2.0 | 1 | dunce 1.0.5 |
| ISC | 1 | libloading 0.8.9 |
| MIT OR Apache-2.0 OR Zlib | 1 | raw-window-handle 0.6.2 |
| MPL-2.0 | 1 | option-ext 0.2.0 |
| Zlib OR Apache-2.0 OR MIT | 1 | bytemuck 1.25.2 |

Notes:

- **MPL-2.0 (weak, file-level copyleft):** `option-ext` is part of the exe. It
  is used unmodified; its source code is at
  <https://crates.io/crates/option-ext>. `cssparser`, `cssparser-macros`,
  `selectors` and `dtoa-short` are also MPL-2.0, but they are only used while
  building and are not part of the exe.
- No crate is licensed only under GPL, LGPL or AGPL.
- **Unicode-3.0**, **ISC**, **BSD-3-Clause** and **Apache-2.0** are permissive
  licenses that ask for their notices to be kept.

To update this table and `THIRD_PARTY_LICENSES.txt` after changing dependencies:

```
py araclar/lisans_uret.py
cargo tree --locked -p corexv2fan -e normal,no-proc-macro --target x86_64-pc-windows-msvc --prefix none -f "{l} | {p}"
```
