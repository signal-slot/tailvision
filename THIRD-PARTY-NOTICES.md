# Third-party notices

tailvision itself is MIT licensed (see [LICENSE](LICENSE)). This file lists the
third-party Rust crates that are linked into the release binaries and quotes the
notices their licences require.

Scope: the *normal* dependency tree (`cargo tree -e normal`) of both release
targets, `arm-unknown-linux-musleabihf` (Raspberry Pi Zero) and
`riscv64gc-unknown-linux-musl` (LicheeRV Nano). Build-only crates (build
scripts, dev-dependencies) are not linked and are not listed. Proc-macro crates
appear in the normal tree and are listed for completeness.

Produced on 2026-12-15 from the lock file with:

```
cargo tree -e normal --target arm-unknown-linux-musleabihf --prefix none -f '{p} {l}'
cargo tree -e normal --target riscv64gc-unknown-linux-musl --prefix none -f '{p} {l}'
cargo metadata --locked
```

and by reading the licence files in each crate's registry source
(`LICENSE*`, `COPYING*`, `NOTICE*`, `UNLICENSE`). No crate ships a `NOTICE`
file. For crates offered under several licences, tailvision uses the MIT
option where one exists, otherwise BSD, otherwise Apache-2.0 (the "used"
column below).


Counts: 215 crates (name+version) on arm-unknown-linux-musleabihf, 215 on riscv64gc-unknown-linux-musl, 215 in the union.

Per-target difference: none; both trees contain exactly the same crates and versions.

## Crates

Format: `name` version — SPDX expression (licence used by tailvision).

- `ab_glyph` 0.2.33 — Apache-2.0 (used: Apache-2.0)
- `ab_glyph_rasterizer` 0.1.10 — Apache-2.0 (used: Apache-2.0)
- `adler2` 2.0.1 — 0BSD OR MIT OR Apache-2.0 (used: MIT)
- `aligned` 0.4.3 — MIT OR Apache-2.0 (used: MIT)
- `aligned-vec` 0.6.4 — MIT (used: MIT)
- `anstream` 1.0.0 — MIT OR Apache-2.0 (used: MIT)
- `anstyle` 1.0.14 — MIT OR Apache-2.0 (used: MIT)
- `anstyle-parse` 1.0.0 — MIT OR Apache-2.0 (used: MIT)
- `anstyle-query` 1.1.5 — MIT OR Apache-2.0 (used: MIT)
- `anyhow` 1.0.104 — MIT OR Apache-2.0 (used: MIT)
- `approx` 0.5.1 — Apache-2.0 (used: Apache-2.0)
- `arg_enum_proc_macro` 0.3.4 — MIT (used: MIT)
- `arrayvec` 0.7.8 — MIT OR Apache-2.0 (used: MIT)
- `as-slice` 0.2.1 — MIT OR Apache-2.0 (used: MIT)
- `async-trait` 0.1.92 — MIT OR Apache-2.0 (used: MIT)
- `atomic-waker` 1.1.2 — Apache-2.0 OR MIT (used: MIT)
- `av-scenechange` 0.14.1 — MIT (used: MIT)
- `av1-grain` 0.2.5 — BSD-2-Clause (used: BSD-2-Clause)
- `avif-serialize` 0.8.9 — BSD-3-Clause (used: BSD-3-Clause)
- `axum` 0.8.9 — MIT (used: MIT)
- `axum-core` 0.5.6 — MIT (used: MIT)
- `base64` 0.23.1 — MIT OR Apache-2.0 (used: MIT)
- `bit_field` 0.10.3 — Apache-2.0/MIT (used: MIT)
- `bitflags` 2.13.2 — MIT OR Apache-2.0 (used: MIT)
- `bitstream-io` 4.10.0 — MIT/Apache-2.0 (used: MIT)
- `block-buffer` 0.12.2 — MIT OR Apache-2.0 (used: MIT)
- `bytemuck` 1.25.2 — Zlib OR Apache-2.0 OR MIT (used: MIT)
- `byteorder-lite` 0.1.0 — Unlicense OR MIT (used: MIT)
- `bytes` 1.12.1 — MIT (used: MIT)
- `cfg-if` 1.0.5 — MIT OR Apache-2.0 (used: MIT)
- `chacha20` 0.10.2 — MIT OR Apache-2.0 (used: MIT)
- `chrono` 0.4.45 — MIT OR Apache-2.0 (used: MIT OR Apache-2.0)
- `clap` 4.6.7 — MIT OR Apache-2.0 (used: MIT)
- `clap_builder` 4.6.7 — MIT OR Apache-2.0 (used: MIT)
- `clap_derive` 4.6.7 — MIT OR Apache-2.0 (used: MIT)
- `clap_lex` 1.1.1 — MIT OR Apache-2.0 (used: MIT)
- `color_quant` 1.1.0 — MIT (used: MIT)
- `colorchoice` 1.0.5 — MIT OR Apache-2.0 (used: MIT)
- `const-oid` 0.10.3 — Apache-2.0 OR MIT (used: MIT)
- `crc32fast` 1.5.2 — MIT OR Apache-2.0 (used: MIT)
- `crossbeam-deque` 0.8.8 — MIT OR Apache-2.0 (used: MIT)
- `crossbeam-epoch` 0.9.21 — MIT OR Apache-2.0 (used: MIT)
- `crossbeam-utils` 0.8.23 — MIT OR Apache-2.0 (used: MIT)
- `crypto-common` 0.2.2 — MIT OR Apache-2.0 (used: MIT)
- `darling` 0.24.1 — MIT (used: MIT)
- `darling_core` 0.24.1 — MIT (used: MIT)
- `darling_macro` 0.24.1 — MIT (used: MIT)
- `digest` 0.11.3 — MIT OR Apache-2.0 (used: MIT)
- `dyn-clone` 1.0.20 — MIT OR Apache-2.0 (used: MIT)
- `either` 1.18.0 — MIT OR Apache-2.0 (used: MIT)
- `equator` 0.4.2 — MIT (used: MIT)
- `equator-macro` 0.4.2 — MIT (used: MIT)
- `equivalent` 1.0.2 — Apache-2.0 OR MIT (used: MIT)
- `errno` 0.3.14 — MIT OR Apache-2.0 (used: MIT)
- `exr` 1.74.2 — BSD-3-Clause (used: BSD-3-Clause)
- `fax` 0.2.7 — MIT (used: MIT)
- `fdeflate` 0.3.7 — MIT OR Apache-2.0 (used: MIT)
- `flate2` 1.1.10 — MIT OR Apache-2.0 (used: MIT)
- `form_urlencoded` 1.2.2 — MIT OR Apache-2.0 (used: MIT)
- `futures` 0.3.34 — MIT OR Apache-2.0 (used: MIT)
- `futures-channel` 0.3.34 — MIT OR Apache-2.0 (used: MIT)
- `futures-core` 0.3.34 — MIT OR Apache-2.0 (used: MIT)
- `futures-executor` 0.3.34 — MIT OR Apache-2.0 (used: MIT)
- `futures-io` 0.3.34 — MIT OR Apache-2.0 (used: MIT)
- `futures-macro` 0.3.34 — MIT OR Apache-2.0 (used: MIT)
- `futures-sink` 0.3.34 — MIT OR Apache-2.0 (used: MIT)
- `futures-task` 0.3.34 — MIT OR Apache-2.0 (used: MIT)
- `futures-util` 0.3.34 — MIT OR Apache-2.0 (used: MIT)
- `getrandom` 0.4.3 — MIT OR Apache-2.0 (used: MIT)
- `gif` 0.14.2 — MIT OR Apache-2.0 (used: MIT)
- `half` 2.7.1 — MIT OR Apache-2.0 (used: MIT)
- `hashbrown` 0.17.1 — MIT OR Apache-2.0 (used: MIT)
- `heck` 0.5.0 — MIT OR Apache-2.0 (used: MIT)
- `http` 1.5.0 — MIT OR Apache-2.0 (used: MIT)
- `http-body` 1.1.0 — MIT (used: MIT)
- `http-body-util` 0.1.5 — MIT (used: MIT)
- `httparse` 1.10.1 — MIT OR Apache-2.0 (used: MIT)
- `httpdate` 1.0.3 — MIT OR Apache-2.0 (used: MIT)
- `hybrid-array` 0.4.16 — MIT OR Apache-2.0 (used: MIT)
- `hyper` 1.11.1 — MIT (used: MIT)
- `hyper-util` 0.1.21 — MIT (used: MIT)
- `ident_case` 1.0.1 — MIT/Apache-2.0 (used: MIT/Apache-2.0)
- `image` 0.25.10 — MIT OR Apache-2.0 (used: MIT)
- `image-webp` 0.2.4 — MIT OR Apache-2.0 (used: MIT)
- `imageproc` 0.27.0 — MIT (used: MIT)
- `imgref` 1.12.3 — CC0-1.0 OR Apache-2.0 (used: Apache-2.0)
- `indexmap` 2.14.2 — Apache-2.0 OR MIT (used: MIT)
- `is_terminal_polyfill` 1.70.2 — MIT OR Apache-2.0 (used: MIT)
- `itertools` 0.14.0 — MIT OR Apache-2.0 (used: MIT)
- `itoa` 1.0.18 — MIT OR Apache-2.0 (used: MIT)
- `jpeg-encoder` 0.7.1 — (MIT OR Apache-2.0) AND IJG (used: MIT)
- `lazy_static` 1.5.1 — MIT OR Apache-2.0 (used: MIT)
- `lebe` 0.5.3 — BSD-3-Clause (used: BSD)
- `libc` 0.2.190 — MIT OR Apache-2.0 (used: MIT)
- `libm` 0.2.16 — MIT (used: MIT)
- `log` 0.4.34 — MIT OR Apache-2.0 (used: MIT)
- `loop9` 0.1.5 — MIT (used: MIT)
- `matchers` 0.2.0 — MIT (used: MIT)
- `matchit` 0.8.4 — MIT AND BSD-3-Clause (used: MIT AND BSD-3-Clause)
- `matrixmultiply` 0.3.11 — MIT/Apache-2.0 (used: MIT)
- `maybe-rayon` 0.1.1 — MIT (used: MIT)
- `memchr` 2.8.3 — Unlicense OR MIT (used: MIT)
- `mime` 0.3.17 — MIT OR Apache-2.0 (used: MIT)
- `miniz_oxide` 0.8.9 — MIT OR Zlib OR Apache-2.0 (used: MIT)
- `miniz_oxide` 0.9.1 — MIT OR Zlib OR Apache-2.0 (used: MIT)
- `mio` 1.2.4 — MIT (used: MIT)
- `moxcms` 0.8.1 — BSD-3-Clause OR Apache-2.0 (used: Apache-2.0)
- `nalgebra` 0.35.0 — Apache-2.0 (used: Apache-2.0)
- `new_debug_unreachable` 1.0.6 — MIT (used: MIT)
- `no_std_io2` 0.9.4 — Apache-2.0 OR MIT (used: MIT)
- `nom` 8.0.0 — MIT (used: MIT)
- `noop_proc_macro` 0.3.0 — MIT (used: MIT)
- `nu-ansi-term` 0.50.3 — MIT (used: MIT)
- `num` 0.4.3 — MIT OR Apache-2.0 (used: MIT)
- `num-bigint` 0.4.8 — MIT OR Apache-2.0 (used: MIT)
- `num-complex` 0.4.6 — MIT OR Apache-2.0 (used: MIT)
- `num-derive` 0.4.2 — MIT OR Apache-2.0 (used: MIT)
- `num-integer` 0.1.47 — MIT OR Apache-2.0 (used: MIT)
- `num-iter` 0.1.46 — MIT OR Apache-2.0 (used: MIT)
- `num-rational` 0.4.2 — MIT OR Apache-2.0 (used: MIT)
- `num-traits` 0.2.19 — MIT OR Apache-2.0 (used: MIT)
- `once_cell` 1.21.4 — MIT OR Apache-2.0 (used: MIT)
- `owned_ttf_parser` 0.25.3 — Apache-2.0 (used: Apache-2.0)
- `paste` 1.0.15 — MIT OR Apache-2.0 (used: MIT)
- `pastey` 0.1.1 — MIT OR Apache-2.0 (used: MIT)
- `pastey` 0.2.3 — MIT OR Apache-2.0 (used: MIT)
- `percent-encoding` 2.3.2 — MIT OR Apache-2.0 (used: MIT)
- `pin-project-lite` 0.2.19 — Apache-2.0 OR MIT (used: MIT)
- `png` 0.18.1 — MIT OR Apache-2.0 (used: MIT)
- `primal-check` 0.3.4 — MIT OR Apache-2.0 (used: MIT)
- `proc-macro2` 1.0.107 — MIT OR Apache-2.0 (used: MIT)
- `profiling` 1.0.18 — MIT OR Apache-2.0 (used: MIT OR Apache-2.0)
- `profiling-procmacros` 1.0.18 — MIT OR Apache-2.0 (used: MIT OR Apache-2.0)
- `pulp` 0.22.3 — MIT (used: MIT)
- `pulp-wasm-simd-flag` 0.1.1 — MIT (used: MIT)
- `pxfm` 0.1.30 — BSD-3-Clause OR Apache-2.0 (used: Apache-2.0)
- `qoi` 0.4.1 — MIT/Apache-2.0 (used: MIT)
- `quick-error` 2.0.1 — MIT/Apache-2.0 (used: MIT)
- `quote` 1.0.47 — MIT OR Apache-2.0 (used: MIT)
- `rand` 0.10.3 — MIT OR Apache-2.0 (used: MIT)
- `rand_core` 0.10.1 — MIT OR Apache-2.0 (used: MIT)
- `rand_distr` 0.6.0 — MIT OR Apache-2.0 (used: MIT)
- `rav1e` 0.8.1 — BSD-2-Clause (used: BSD-2-Clause)
- `ravif` 0.13.0 — BSD-3-Clause (used: BSD-3-Clause)
- `rawpointer` 0.2.1 — MIT/Apache-2.0 (used: MIT)
- `rayon` 1.12.0 — MIT OR Apache-2.0 (used: MIT)
- `rayon-core` 1.13.0 — MIT OR Apache-2.0 (used: MIT)
- `reborrow` 0.5.5 — MIT (used: MIT)
- `ref-cast` 1.0.27 — MIT OR Apache-2.0 (used: MIT)
- `ref-cast-impl` 1.0.27 — MIT OR Apache-2.0 (used: MIT)
- `regex-automata` 0.4.18 — MIT OR Apache-2.0 (used: MIT)
- `regex-syntax` 0.8.11 — MIT OR Apache-2.0 (used: MIT)
- `rgb` 0.8.53 — MIT (used: MIT)
- `rmcp` 3.9.0 — Apache-2.0 (used: Apache-2.0)
- `rmcp-macros` 3.9.0 — Apache-2.0 (used: Apache-2.0)
- `rustdct` 0.7.1 — MIT OR Apache-2.0 (used: MIT)
- `rustfft` 6.4.1 — MIT OR Apache-2.0 (used: MIT)
- `ryu` 1.0.23 — Apache-2.0 OR BSL-1.0 (used: Apache-2.0)
- `schemars` 1.2.2 — MIT (used: MIT)
- `schemars_derive` 1.2.2 — MIT (used: MIT)
- `serde` 1.0.230 — MIT OR Apache-2.0 (used: MIT)
- `serde_core` 1.0.230 — MIT OR Apache-2.0 (used: MIT)
- `serde_derive` 1.0.230 — MIT OR Apache-2.0 (used: MIT)
- `serde_derive_internals` 0.30.0 — MIT OR Apache-2.0 (used: MIT)
- `serde_json` 1.0.157 — MIT OR Apache-2.0 (used: MIT)
- `serde_path_to_error` 0.1.20 — MIT OR Apache-2.0 (used: MIT)
- `serde_urlencoded` 0.7.1 — MIT/Apache-2.0 (used: MIT)
- `sha2` 0.11.3 — MIT OR Apache-2.0 (used: MIT)
- `sharded-slab` 0.1.7 — MIT (used: MIT)
- `signal-hook-registry` 1.4.8 — MIT OR Apache-2.0 (used: MIT)
- `simba` 0.10.2 — Apache-2.0 (used: Apache-2.0)
- `simd-adler32` 0.3.10 — MIT (used: MIT)
- `simd_helpers` 0.1.0 — MIT (used: MIT)
- `slab` 0.4.12 — MIT (used: MIT)
- `smallvec` 1.16.2 — MIT OR Apache-2.0 (used: MIT)
- `socket2` 0.6.5 — MIT OR Apache-2.0 (used: MIT)
- `sse-stream` 0.2.6 — MIT OR Apache-2.0 (used: MIT)
- `stable_deref_trait` 1.2.1 — MIT OR Apache-2.0 (used: MIT)
- `strength_reduce` 0.2.4 — MIT OR Apache-2.0 (used: MIT)
- `strsim` 0.11.1 — MIT (used: MIT)
- `syn` 2.0.119 — MIT OR Apache-2.0 (used: MIT)
- `syn` 3.0.6 — MIT OR Apache-2.0 (used: MIT)
- `sync_wrapper` 1.0.2 — Apache-2.0 (used: Apache-2.0)
- `thiserror` 2.0.21 — MIT OR Apache-2.0 (used: MIT)
- `thiserror-impl` 2.0.21 — MIT OR Apache-2.0 (used: MIT)
- `thread_local` 1.1.10 — MIT OR Apache-2.0 (used: MIT)
- `tiff` 0.11.3 — MIT (used: MIT)
- `tokio` 1.54.2 — MIT (used: MIT)
- `tokio-macros` 2.7.2 — MIT (used: MIT)
- `tokio-stream` 0.1.19 — MIT (used: MIT)
- `tokio-util` 0.7.19 — MIT (used: MIT)
- `tower` 0.5.3 — MIT (used: MIT)
- `tower-layer` 0.3.3 — MIT (used: MIT)
- `tower-service` 0.3.3 — MIT (used: MIT)
- `tracing` 0.1.44 — MIT (used: MIT)
- `tracing-attributes` 0.1.31 — MIT (used: MIT)
- `tracing-core` 0.1.36 — MIT (used: MIT)
- `tracing-log` 0.2.0 — MIT (used: MIT)
- `tracing-subscriber` 0.3.23 — MIT (used: MIT)
- `transpose` 0.2.3 — MIT OR Apache-2.0 (used: MIT)
- `ttf-parser` 0.25.1 — MIT OR Apache-2.0 (used: MIT)
- `typenum` 1.20.1 — MIT OR Apache-2.0 (used: MIT)
- `unicode-ident` 1.0.26 — (MIT OR Apache-2.0) AND Unicode-3.0 (used: MIT)
- `utf8parse` 0.2.2 — Apache-2.0 OR MIT (used: MIT)
- `uuid` 1.27.0 — Apache-2.0 OR MIT (used: MIT)
- `v_frame` 0.3.9 — BSD-2-Clause (used: BSD-2-Clause)
- `weezl` 0.1.12 — MIT OR Apache-2.0 (used: MIT)
- `wide` 1.7.1 — Zlib OR Apache-2.0 OR MIT (used: MIT)
- `y4m` 0.8.0 — MIT (used: MIT)
- `zerocopy` 0.8.59 — BSD-2-Clause OR Apache-2.0 OR MIT (used: MIT)
- `zerocopy-derive` 0.8.59 — BSD-2-Clause OR Apache-2.0 OR MIT (used: MIT)
- `zmij` 1.0.23 — MIT (used: MIT)
- `zune-core` 0.5.3 — MIT OR Apache-2.0 OR Zlib (used: MIT)
- `zune-inflate` 0.2.54 — MIT OR Apache-2.0 OR Zlib (used: MIT OR Apache-2.0 OR Zlib)
- `zune-jpeg` 0.5.15 — MIT OR Apache-2.0 OR Zlib (used: MIT)

No crate in either tree requires GPL, AGPL or LGPL terms; every expression
above offers or consists of permissive licences only.

## Notices that need particular attention

### jpeg-encoder: Independent JPEG Group

`jpeg-encoder` 0.7.1 is `(MIT OR Apache-2.0) AND IJG`. Its DCT code
(`src/fdct.rs`, `src/avx2/fdct.rs`) is derived from IJG/mozjpeg code. The
crate's own `LICENSE-IJG` carries the IJG terms. Their condition (2) applies to
executable-only distribution, which is how tailvision binaries and SD images
are shipped:

> This software is based in part on the work of the Independent JPEG Group.

(The required form is "this software is based in part on the work of the
Independent JPEG Group".) The IJG notice, as shipped in the crate's `LICENSE-IJG`:

```

jpeg-encoder IJG License
========================

The jpeg-encoder crate declares license "(MIT OR Apache-2.0) AND IJG".
The published crate includes MIT and Apache license files, but it does not
currently include a top-level IJG license file. This Chromium-local file
documents the IJG terms for the IJG-derived portions of jpeg-encoder until the
crate publishes the missing license file upstream.

The IJG-derived portions include, at least:

- src/fdct.rs, which is ported from mozjpeg to Rust and states that it was part
  of the Independent JPEG Group's software.
- src/avx2/fdct.rs, which is ported from mozjpeg / jfdctint-avx2.asm to Rust
  and states that it is based on the x86 SIMD extension for the IJG JPEG
  library.

In the IJG terms below, "this software" refers to the IJG-derived portions of
jpeg-encoder listed above, not to the jpeg-encoder crate as a whole. The rest
of jpeg-encoder remains covered by the crate's MIT OR Apache-2.0 terms.

Conditions of distribution and use
==================================

In plain English:

1. We don't promise that this software works.  (But if you find any bugs,
   please let us know!)
2. You can use this software for whatever you want.  You don't have to pay us.
3. You may not pretend that you wrote this software. If you use it in a
   program, you must acknowledge somewhere in your documentation that
   you've used the IJG code.

In legalese:

The authors make NO WARRANTY or representation, either express or implied,
with respect to this software, its quality, accuracy, merchantability, or
fitness for a particular purpose.  This software is provided "AS IS", and you,
its user, assume the entire risk as to its quality and accuracy.

This software is copyright (C) 1991-2020, Thomas G. Lane, Guido Vollbeding.
All Rights Reserved except as specified below.

Permission is hereby granted to use, copy, modify, and distribute this
software (or portions thereof) for any purpose, without fee, subject to these
conditions:
(1) If any part of the source code for this software is distributed, then this
README file must be included, with this copyright and no-warranty notice
unaltered; and any additions, deletions, or changes to the original files
must be clearly indicated in accompanying documentation.
(2) If only executable code is distributed, then the accompanying
documentation must state that "this software is based in part on the work of
the Independent JPEG Group".
(3) Permission for use of this software is granted only if the user accepts
full responsibility for any undesirable consequences; the authors accept
NO LIABILITY for damages of any kind.

These conditions apply to any software derived from or based on the IJG code,
not just to the unmodified library.  If you use our work, you ought to
acknowledge us.

Permission is NOT granted for the use of any IJG author's name or company name
in advertising or publicity relating to this software or products derived from
it. This software may be referred to only as "the Independent JPEG Group's
software".

We specifically permit and encourage the use of this software as the basis of
commercial products, provided that all warranty or liability claims are
assumed by the product vendor.
```

### unicode-ident: Unicode-3.0

`unicode-ident` is `(MIT OR Apache-2.0) AND Unicode-3.0`. The Unicode data tables need this notice (`LICENSE-UNICODE`):

```
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2023 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.
```

### matchit: additional BSD-3-Clause (httprouter)

`matchit` is `MIT AND BSD-3-Clause`; its router derives from julienschmidt/httprouter. Both notices apply. The MIT one is in the MIT section below; the BSD one (`LICENSE.httprouter`):

```
BSD 3-Clause License

Copyright (c) 2013, Julien Schmidt
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### libm: derived musl / fdlibm code

`libm` is MIT, but its `LICENSE.txt` adds the notices below for code derived from musl libc (itself derived from Sun fdlibm, FreeBSD msun and ARM optimized routines). Quoted from `LICENSE.txt`:

```
This Rust library contains the following copyrights:

    Copyright (c) 2018 Jorge Aparicio

Portions of this software are derived from third-party works licensed under
terms compatible with the above MIT license:

* musl libc https://www.musl-libc.org/. This library contains the following
  copyright:

      Copyright © 2005-2020 Rich Felker, et al.

* The CORE-MATH project https://core-math.gitlabpages.inria.fr/. CORE-MATH
  routines are available under the MIT license on a per-file basis.

The musl libc COPYRIGHT file also includes the following notice relevant to
math portions of the library:

------------------------------------------------------------------------------
Much of the math library code (src/math/* and src/complex/*) is
Copyright © 1993,2004 Sun Microsystems or
Copyright © 2003-2011 David Schultz or
Copyright © 2003-2009 Steven G. Kargl or
Copyright © 2003-2009 Bruce D. Evans or
Copyright © 2008 Stephen L. Moshier or
Copyright © 2017-2018 Arm Limited
and labelled as such in comments in the individual source files. All
have been licensed under extremely permissive terms.
------------------------------------------------------------------------------

Copyright notices are retained in src/* files where relevant.
```

### exr: BSD-3-Clause, two copyright holders

`exr` `LICENSE.md` quotes the OpenEXR project notice and the exrs project notice; both are BSD-3-Clause with the text below.

```
# Licenses

This Rust implementation of the OpenEXR image format
and the exrs crate are not affiliated with the 
[OpenEXR project](https://www.openexr.com/) or the 
[ACADEMY SOFTWARE FOUNDATION](https://www.aswf.io/).


## The OpenEXR Image Format: [BSD-3-Clause](https://github.com/AcademySoftwareFoundation/openexr/blob/master/LICENSE.md)
Copyright (c) Contributors to the OpenEXR Project. All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## The `exrs` Project, and independent Rust implementation of the official OpenEXR Image Format: Also [BSD-3-Clause](https://github.com/AcademySoftwareFoundation/openexr/blob/master/LICENSE.md)
Copyright (c) Contributors to the exrs Project. All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### Crates without a licence file

These crates declare their licence in `Cargo.toml` but ship no licence file in the published package; tailvision uses the MIT option and relies on the MIT text below. No copyright line is published for them, so the author fields of their manifests are given.

- `profiling` 1.0.18 — MIT OR Apache-2.0; authors: Philip Degarmo <aclysma@gmail.com>; repository: https://github.com/aclysma/profiling
- `profiling-procmacros` 1.0.18 — MIT OR Apache-2.0; authors: Philip Degarmo <aclysma@gmail.com>; repository: https://github.com/aclysma/profiling
- `pulp-wasm-simd-flag` 0.1.1 — MIT; authors: sarah quiñones <sarah@veganb.tw>; repository: https://github.com/sarah-quinones/pulp/
- `simd_helpers` 0.1.0 — MIT; authors: Luca Barbato <lu_zero@gentoo.org>; repository: https://github.com/lu-zero/simd_helpers
- `zune-inflate` 0.2.54 — MIT OR Apache-2.0 OR Zlib; authors: not stated; repository: not stated

## MIT licence

Applies to every crate whose used licence is MIT above. The permission notice is identical across these crates (wording of the heading aside); only the copyright line differs. Text as shipped by the crates:

```
Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

Copyright lines, as written in each crate's licence file (crates with no line in their file are covered by the permission notice and the manifest authors):

- (no copyright line in licence file) — `adler2` 2.0.1, `anyhow` 1.0.104, `async-trait` 0.1.92, `atomic-waker` 1.1.2, `dyn-clone` 1.0.20, `fdeflate` 0.3.7, `half` 2.7.1, `ident_case` 1.0.1, `image` 0.25.10, `image-webp` 0.2.4, `itoa` 1.0.18, `lazy_static` 1.5.1, `loop9` 0.1.5, `once_cell` 1.21.4, `paste` 1.0.15, `pastey` 0.1.1, `pastey` 0.2.3, `pin-project-lite` 0.2.19, `proc-macro2` 1.0.107, `quote` 1.0.47, `ref-cast` 1.0.27, `ref-cast-impl` 1.0.27, `serde` 1.0.230, `serde_core` 1.0.230, `serde_derive` 1.0.230, `serde_derive_internals` 0.30.0, `serde_json` 1.0.157, `serde_path_to_error` 0.1.20, `syn` 2.0.119, `syn` 3.0.6, `thiserror` 2.0.21, `thiserror-impl` 2.0.21, `unicode-ident` 1.0.26, `zmij` 1.0.23
- Copyright (c) 2006-2009 Graydon Hoare — `sha2` 0.11.3
- Copyright (c) 2009-2013 Mozilla Foundation — `sha2` 0.11.3
- Copyright (c) 2010 The Rust Project Developers — `rayon` 1.12.0, `rayon-core` 1.13.0
- Copyright (c) 2013-2016 The rust-url developers — `form_urlencoded` 1.2.2
- Copyright (c) 2013-2025 The rust-url developers — `percent-encoding` 2.3.2
- Copyright (c) 2014 Alex Crichton — `cfg-if` 1.0.5, `socket2` 0.6.5
- Copyright (c) 2014 Benjamin Sago — `nu-ansi-term` 0.50.3
- Copyright (c) 2014 Carl Lerche and other MIO contributors — `mio` 1.2.4
- Copyright (c) 2014 Chris Wong — `errno` 0.3.14
- Copyright (c) 2014 Huon Wilson — `primal-check` 0.3.4
- Copyright (c) 2014 Paho Lurie-Gregg — `typenum` 1.20.1
- Copyright (c) 2014 Sean McArthur — `mime` 0.3.17
- Copyright (c) 2014 The Rust Project Developers — `bitflags` 2.13.2, `getrandom` 0.4.3, `log` 0.4.34, `num` 0.4.3, `num-bigint` 0.4.8, `num-complex` 0.4.6, `num-derive` 0.4.2, `num-integer` 0.1.47, `num-iter` 0.1.46, `num-rational` 0.4.2, `num-traits` 0.2.19, `rand` 0.10.3, `regex-automata` 0.4.18, `regex-syntax` 0.8.11, `uuid` 1.27.0
- Copyright (c) 2014, Kang Seonghoon. — `chrono` 0.4.45
- Copyright (c) 2014-2019 Geoffroy Couprie — `nom` 8.0.0
- Copyright (c) 2014-2026 Alex Crichton — `flate2` 1.1.10
- Copyright (c) 2014-2026 Sean McArthur — `hyper` 1.11.1
- Copyright (c) 2015 — `either` 1.18.0, `itertools` 0.14.0, `rawpointer` 0.2.1
- Copyright (c) 2015 Andrew Gallant — `byteorder-lite` 0.1.0, `memchr` 2.8.3
- Copyright (c) 2015 Danny Guo — `strsim` 0.11.1
- Copyright (c) 2015 Jonathan Reem — `new_debug_unreachable` 1.0.6
- Copyright (c) 2015 PistonDevelopers — `imageproc` 0.27.0
- Copyright (c) 2015 The Rust Project Developers — `heck` 0.5.0
- Copyright (c) 2015 The RustFFT Developers — `rustdct` 0.7.1, `rustfft` 6.4.1, `strength_reduce` 0.2.4
- Copyright (c) 2015 The quick-error Developers — `quick-error` 2.0.1
- Copyright (c) 2015 nwin — `gif` 0.14.2, `png` 0.18.1
- Copyright (c) 2015-2019 PistonDevelopers — `y4m` 0.8.0
- Copyright (c) 2015-2025 Sean McArthur — `httparse` 1.10.1
- Copyright (c) 2016 - 2023 Ulrik Sverdrup "bluss" — `matrixmultiply` 0.3.11
- Copyright (c) 2016 Alex Crichton — `futures` 0.3.34, `futures-channel` 0.3.34, `futures-core` 0.3.34, `futures-executor` 0.3.34, `futures-io` 0.3.34, `futures-macro` 0.3.34, `futures-sink` 0.3.34, `futures-task` 0.3.34, `futures-util` 0.3.34
- Copyright (c) 2016 Amanieu d'Antras — `hashbrown` 0.17.1
- Copyright (c) 2016 Anthony Ramine — `serde_urlencoded` 0.7.1
- Copyright (c) 2016 Artyom Pavlov — `sha2` 0.11.3
- Copyright (c) 2016 Joe Wilm — `utf8parse` 0.2.2
- Copyright (c) 2016 Philipp Oppermann — `bit_field` 0.10.3
- Copyright (c) 2016 PistonDevelopers — `color_quant` 1.1.0
- Copyright (c) 2016 Pyfisch — `httpdate` 1.0.3
- Copyright (c) 2016 The Rust Project Developers — `thread_local` 1.1.10
- Copyright (c) 2016 Titus Wormer <tituswormer@gmail.com> — `strsim` 0.11.1
- Copyright (c) 2016--2017 — `indexmap` 2.14.2
- Copyright (c) 2016--2023 — `equivalent` 1.0.2
- Copyright (c) 2016-2026 The RustCrypto Project Developers — `sha2` 0.11.3
- Copyright (c) 2017 Artyom Pavlov — `digest` 0.11.3
- Copyright (c) 2017 Brian Langenberger — `bitstream-io` 4.10.0
- Copyright (c) 2017 Frommi — `miniz_oxide` 0.8.9, `miniz_oxide` 0.9.1
- Copyright (c) 2017 Jorge Aparicio — `aligned` 0.4.3
- Copyright (c) 2017 Robert Grosse — `stable_deref_trait` 1.2.1
- Copyright (c) 2017 Ted Driggs — `darling` 0.24.1, `darling_core` 0.24.1, `darling_macro` 0.24.1
- Copyright (c) 2017 The Tokio Authors — `futures` 0.3.34, `futures-channel` 0.3.34, `futures-core` 0.3.34, `futures-executor` 0.3.34, `futures-io` 0.3.34, `futures-macro` 0.3.34, `futures-sink` 0.3.34, `futures-task` 0.3.34, `futures-util` 0.3.34
- Copyright (c) 2017 http-rs authors — `http` 1.5.0
- Copyright (c) 2017 tokio-jsonrpc developers — `signal-hook-registry` 1.4.8
- Copyright (c) 2017-2024 oyvindln — `miniz_oxide` 0.8.9, `miniz_oxide` 0.9.1
- Copyright (c) 2017-2025 RustCrypto Developers — `digest` 0.11.3
- Copyright (c) 2018 Akash Kurdekar — `strsim` 0.11.1
- Copyright (c) 2018 Ashley Mannix, Christopher Armstrong, Dylan DPC, Hunar Roop Kahlon — `uuid` 1.27.0
- Copyright (c) 2018 Carl Lerche — `bytes` 1.12.1
- Copyright (c) 2018 Jorge Aparicio — `as-slice` 0.2.1, `libm` 0.2.16
- Copyright (c) 2018 Luca Barbato — `arg_enum_proc_macro` 0.3.4
- Copyright (c) 2018 PistonDevelopers — `tiff` 0.11.3
- Copyright (c) 2018 Sam Rijs, Alex Crichton and contributors — `crc32fast` 1.5.2
- Copyright (c) 2018 The Servo Project Developers — `smallvec` 1.16.2
- Copyright (c) 2018 Yevhenii Reizner — `ttf-parser` 0.25.1
- Copyright (c) 2018-2025 The RustCrypto Project Developers — `block-buffer` 0.12.2
- Copyright (c) 2018-2026 The Rand Project Developers — `rand_core` 0.10.1
- Copyright (c) 2018-2026 The rust-random Project Developers — `getrandom` 0.4.3
- Copyright (c) 2019 Carl Lerche — `slab` 0.4.12
- Copyright (c) 2019 Daniel "Lokathor" Gee. — `bytemuck` 1.25.2
- Copyright (c) 2019 Eliza Weisman — `matchers` 0.2.0, `sharded-slab` 0.1.7
- Copyright (c) 2019 Graham Esau — `schemars` 1.2.2, `schemars_derive` 1.2.2
- Copyright (c) 2019 Kornel — `rgb` 0.8.53
- Copyright (c) 2019 Luca Barbato — `noop_proc_macro` 0.3.0
- Copyright (c) 2019 Multimedia and Rust — `av-scenechange` 0.14.1
- Copyright (c) 2019 The Crossbeam Project Developers — `crossbeam-deque` 0.8.8, `crossbeam-epoch` 0.9.21, `crossbeam-utils` 0.8.23
- Copyright (c) 2019 Tokio Contributors — `tracing` 0.1.44, `tracing-attributes` 0.1.31, `tracing-core` 0.1.36, `tracing-log` 0.2.0, `tracing-subscriber` 0.3.23
- Copyright (c) 2019 Tower Contributors — `tower` 0.5.3, `tower-layer` 0.3.3, `tower-service` 0.3.3
- Copyright (c) 2019 Yoshua Wuyts — `tokio-macros` 2.7.2
- Copyright (c) 2019 axum Contributors — `axum` 0.8.9
- Copyright (c) 2019 image-rs contributors — `y4m` 0.8.0
- Copyright (c) 2019-2026 Sean McArthur & Hyper Contributors — `http-body` 1.1.0, `http-body-util` 0.1.5
- Copyright (c) 2019-2026 The RustCrypto Project Developers — `chacha20` 0.10.2
- Copyright (c) 2019–2025 axum Contributors — `axum-core` 0.5.6
- Copyright (c) 2020 Daniel "Lokathor" Gee — `wide` 1.7.1
- Copyright (c) 2020-2021  Brendan Molloy <brendan@bbqsrc.net> — `no_std_io2` 0.9.4
- Copyright (c) 2020-2026 The RustCrypto Project Developers — `const-oid` 0.10.3
- Copyright (c) 2021 DutchGhost [constparse.rs] — `matrixmultiply` 0.3.11
- Copyright (c) 2021 Joshua Holmer — `maybe-rayon` 0.1.1
- Copyright (c) 2021 Volker Ströbel <volkerstroebel@mysurdity.de> — `jpeg-encoder` 0.7.1
- Copyright (c) 2021 sarah — `pulp` 0.22.3
- Copyright (c) 2021-2022 The Nushell Project Developers — `nu-ansi-term` 0.50.3
- Copyright (c) 2021-2026 RustCrypto Developers — `crypto-common` 0.2.2
- Copyright (c) 2022 Ibraheem Ahmed — `matchit` 0.8.4
- Copyright (c) 2022 Ivan Smirnov — `qoi` 0.4.1
- Copyright (c) 2022 The transpose Developers — `transpose` 0.2.3
- Copyright (c) 2022 sarah — `aligned-vec` 0.6.4, `reborrow` 0.5.5
- Copyright (c) 2022-2026 The RustCrypto Project Developers — `hybrid-array` 0.4.16
- Copyright (c) 2023 sarah — `equator` 0.4.2, `equator-macro` 0.4.2
- Copyright (c) 2023-2025 Sean McArthur — `hyper-util` 0.1.21
- Copyright (c) 2024 4t145 — `sse-stream` 0.2.6
- Copyright (c) 2025 Alice Maz, Marshall Pierce — `base64` 0.23.1
- Copyright (c) HeroicKatora 2020 — `weezl` 0.1.12
- Copyright (c) Individual contributors — `anstream` 1.0.0, `anstyle` 1.0.14, `anstyle-parse` 1.0.0, `anstyle-query` 1.1.5, `clap` 4.6.7, `clap_builder` 4.6.7, `clap_derive` 4.6.7, `clap_lex` 1.1.1, `colorchoice` 1.0.5, `is_terminal_polyfill` 1.70.2
- Copyright (c) The Rust Project Developers — `libc` 0.2.190
- Copyright (c) Tokio Contributors — `tokio` 1.54.2, `tokio-macros` 2.7.2, `tokio-stream` 0.1.19, `tokio-util` 0.7.19
- Copyright (c) Ulrik Sverdrup "bluss" 2015-2023 — `arrayvec` 0.7.8
- Copyright (c) [2021] [Marvin Countryman] — `simd-adler32` 0.3.10
- Copyright (c) zune-image developers — `zune-core` 0.5.3, `zune-jpeg` 0.5.15
- Copyright 2010-2014 Rich Geldreich and Tenacious Software LLC — `miniz_oxide` 0.8.9, `miniz_oxide` 0.9.1
- Copyright 2013-2014 RAD Game Tools and Valve Software — `miniz_oxide` 0.8.9, `miniz_oxide` 0.9.1
- Copyright 2018 Developers of the Rand project — `rand` 0.10.3, `rand_distr` 0.6.0
- Copyright 2023 The Fuchsia Authors — `zerocopy` 0.8.59, `zerocopy-derive` 0.8.59
- Copyright © 1993,2004 Sun Microsystems or — `libm` 0.2.16
- Copyright © 2003-2009 Bruce D. Evans or — `libm` 0.2.16
- Copyright © 2003-2009 Steven G. Kargl or — `libm` 0.2.16
- Copyright © 2003-2011 David Schultz or — `libm` 0.2.16
- Copyright © 2005-2020 Rich Felker, et al. — `libm` 0.2.16
- Copyright © 2008 Stephen L. Moshier or — `libm` 0.2.16
- Copyright © 2017-2018 Arm Limited — `libm` 0.2.16
- Copyright © 2021 The pdf-rs contributers. — `fax` 0.2.7

## BSD licences

BSD-2-Clause and BSD-3-Clause texts as shipped by the crates using them as their used licence (`exr` and `matchit` are above):

#### `av1-grain` 0.2.5

```
BSD 2-Clause License

Copyright (c) 2022-2022, the rav1e contributors
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

- Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

- Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

#### `avif-serialize` 0.8.9

```
BSD 3-Clause License

Copyright (c) 2020, Cloudflare, Inc.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

#### `lebe` 0.5.3

```
Copyright (c) 2022 Contributors to the lebe Project. All rights reserved.

Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice,
this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
this list of conditions and the following disclaimer in the documentation
and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors
may be used to endorse or promote products derived from this software without
specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE
USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

#### `rav1e` 0.8.1

```
BSD 2-Clause License

Copyright (c) 2017-2023, the rav1e contributors
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

#### `ravif` 0.13.0

```
BSD 3-Clause License

Copyright (c) 2020, Kornel
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

#### `v_frame` 0.3.9

```
BSD 2-Clause License

Copyright (c) 2017-2022, the rav1e contributors
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

- Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

- Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Apache License 2.0

Applies to every crate whose used licence is Apache-2.0 above (those offering
only Apache-2.0, or where MIT/BSD is not provided). The full text, as shipped
by the crates (none adds a NOTICE file or changes the text):

```
Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS
```

## Zlib, BSL-1.0, CC0-1.0, Unlicense, 0BSD

These appear only as alternatives in dual/multi-licence expressions
(`bytemuck`, `miniz_oxide`, `wide`, `zune-*`: Zlib; `ryu`: BSL-1.0; `imgref`:
CC0-1.0; `memchr`, `byteorder-lite`: Unlicense; `adler2`: 0BSD). tailvision
uses the MIT or Apache-2.0 option for each, so no further notice text is
required. Their licence files are in the respective crate sources.

