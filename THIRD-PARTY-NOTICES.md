# Kurumi v0.1.0 Alpha · Third-party notices

**Draft for 0.1.0-alpha.1, x86_64-unknown-linux-gnu.** Distribution clearance is pending. This index travels with the [project license](LICENSE), [MIT](LICENSE-MIT), [Apache 2.0](LICENSE-APACHE), [inventory](docs/LICENSE-INVENTORY.md), [attribution texts](docs/DEPENDENCIES.md) and all files linked below. The inventory includes build and optional inputs for transparency. Inclusion of a notice does not imply shipment of every component it describes.

## Source and compiler

The proposed source package includes Kurumi code and a Cargo lockfile. It does not vendor registry sources, a Rust toolchain or the Ubuntu sysroot. Recipients who add dependencies to a source bundle must review the actual sources, retain their notices and identify changes.

The compiler uses Cranelift and other Rust crates. Retain the Apache license and [LLVM exception](licenses/LLVM-exception.txt) for the applicable packages, including generated material where covered. Preserve relevant copyright, attribution, patent and trademark notices in any redistributed source, mark changed files and retain applicable NOTICE content. The exception has limited conditions. It does not confer a general exemption for the compiler.

The [attribution texts](docs/DEPENDENCIES.md) include the memchr MIT notice, foldhash Zlib terms, Unicode notices and additional math source credits. Keep the [complete libm text](licenses/libm-0.2.16.txt) as well. Do not misrepresent origin. Mark altered Zlib sources plainly and retain their notice. Carry applicable Unicode copyright and permission notices with copies or accompanying documentation.

## Rust and embedded runtime

The Linux compiler includes linked Rust code, Kurumi C support as source bytes and a static Kurumi runtime archive. The archive itself carries Rust library objects, including compiler_builtins. Retain the [Rust 1.100.1 library notices](licenses/Rust-1.100.1-library.html), [compiler-rt terms](docs/LICENSE-compiler-rt.txt), LLVM exception and applicable MIT, Apache, Unicode and legacy notices. The Rust report covers additional platforms and optional code. The Rust libc crate is distinct from GNU libc.

### Development runtime additions

The runtime archive now includes dependencies from [the runtime manifest](crates/runtime/Cargo.toml). Exact versions and source checksums are recorded in [Cargo.lock](Cargo.lock). Preserve the [subtle BSD notice](licenses/runtime/subtle-2.6.1.txt), the MIT notices for [aho-corasick](licenses/runtime/aho-corasick-1.1.5.txt) and [memchr](licenses/runtime/memchr-2.8.4.txt), and the [regex Unicode data terms](licenses/runtime/regex-unicode.txt). The remaining Linux runtime dependencies, including the RustCrypto, regex, time and getrandom crates, offer the Apache 2.0 license. The earlier distribution inventory covers the alpha snapshot. Review linked artifacts and their notices again before redistribution.

## Linux libraries and startup code

This compiler and the tested applications use the system GNU C Library and dynamic loader. GNU libc is covered by the [GNU Lesser General Public License, version 2.1](docs/LICENSE-LGPL-2.1.txt) or later, subject to file-specific terms. See the [Ubuntu libc6 notices](licenses/Ubuntu-libc6.txt). Preserve user replacement with a compatible modified library. Permit modification for the user's own use and reverse engineering for debugging those modifications. Keep this notice and the LGPL text. Any displayed copyright notices must include the required library attribution and license reference. Verify the applicable linking route before distribution.

The compiler depends on the system shared GCC runtime. Startup files and linked runtime code require separate treatment. See [GCC 11 notices](licenses/Ubuntu-gcc-11-base.txt), [shared libgcc notices](licenses/Ubuntu-libgcc-s1.txt), [GPLv3](licenses/GPL-3.0.txt) and the [GCC Runtime Library Exception 3.1](licenses/GCC-exception-3.1.txt). The exception applies only to covered files and eligible combinations. No compiler, linker, sysroot or standalone system library is bundled as a separate tool.

## Redistributing generated applications

Review the actual executable, host toolchain and selected runtime objects. Preserve Kurumi licensing for included Kurumi code and carry applicable Rust, C support, builtins, GCC and libc terms. The tested driver requests static libgcc. A dynamic dependency list alone cannot identify static contributions. Compiler-only crates do not automatically become obligations of the generated program. Include relevant support notices even when distributing without the compiler. Recheck any different linker, library version, target, modified library or bundled dependency.

Do not rely on this draft as permission to ship. Resolve the [open source and relinking questions](docs/LICENSE-INVENTORY.md#distribution-holds) for the exact deliverables.

## Installation tools

Keep this notice set with kurumiup, kurumi-manual and kurumi-launch, including when supplying the launcher separately. The bootstrap script is Kurumi code. The manager, helper and launcher share the Linux x86-64 workspace. This section covers the MIT option for all nine active registry dependencies, including possible transitive contributions. It does not assert that every object survives linking into every tool. The Rust library, native startup and system library sections above also apply where linked. Cosign, GnuPG and the separately provisioned trust root are external prerequisites or release tools.

Both the source and compiler archives carry this document. For a standalone handoff, supply the same notices, project grants, referenced license texts and attribution files alongside the distribution, outside the strict verification directories. Do not omit notices when separating files. The four inactive registry entries are errno, libc, windows-link and windows-sys. This classification is specific to the manager workspace and target.

The following texts are from the checksum-verified crate archives. Identical texts are grouped by origin.

### `adler2-2.0.1/LICENSE-MIT`, `linux-raw-sys-0.12.1/LICENSE-MIT`, `rustix-1.1.6/LICENSE-MIT`

~~~text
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
~~~

### `bitflags-2.13.2/LICENSE-MIT`

~~~text
Copyright (c) 2014 The Rust Project Developers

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
~~~

### `cfg-if-1.0.5/LICENSE-MIT`

~~~text
Copyright (c) 2014 Alex Crichton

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
~~~

### `crc32fast-1.5.6/LICENSE-MIT`

~~~text
MIT License

Copyright (c) 2018 Sam Rijs, Alex Crichton and contributors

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
~~~

### `flate2-1.1.11/LICENSE-MIT`

~~~text
Copyright (c) 2014-2026 Alex Crichton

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
~~~

### `linux-raw-sys-0.12.1/COPYRIGHT`

~~~text
Short version for non-lawyers:

`linux-raw-sys` is triple-licensed under Apache 2.0 with the LLVM Exception,
Apache 2.0, and MIT terms.


Longer version:

Copyrights in the `linux-raw-sys` project are retained by their contributors.
No copyright assignment is required to contribute to the `linux-raw-sys`
project.

Some files include code derived from Rust's `libstd`; see the comments in
the code for details.

Except as otherwise noted (below and/or in individual files), `linux-raw-sys`
is licensed under:

 - the Apache License, Version 2.0, with the LLVM Exception
   <LICENSE-Apache-2.0_WITH_LLVM-exception> or
   <http://llvm.org/foundation/relicensing/LICENSE.txt>
 - the Apache License, Version 2.0
   <LICENSE-APACHE> or
   <http://www.apache.org/licenses/LICENSE-2.0>,
 - or the MIT license
   <LICENSE-MIT> or
   <http://opensource.org/licenses/MIT>,

at your option.
~~~

### `miniz_oxide-0.9.1/LICENSE-MIT.md`

~~~text
MIT License

Copyright 2013-2014 RAD Game Tools and Valve Software
Copyright 2010-2014 Rich Geldreich and Tenacious Software LLC
Copyright (c) 2017 Frommi
Copyright (c) 2017-2024 oyvindln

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
~~~

### `rustix-1.1.6/COPYRIGHT`

~~~text
Short version for non-lawyers:

`rustix` is triple-licensed under Apache 2.0 with the LLVM Exception,
Apache 2.0, and MIT terms.


Longer version:

Copyrights in the `rustix` project are retained by their contributors.
No copyright assignment is required to contribute to the `rustix`
project.

Some files include code derived from Rust's `libstd`; see the comments in
the code for details.

Except as otherwise noted (below and/or in individual files), `rustix`
is licensed under:

 - the Apache License, Version 2.0, with the LLVM Exception
   <LICENSE-Apache-2.0_WITH_LLVM-exception> or
   <http://llvm.org/foundation/relicensing/LICENSE.txt>
 - the Apache License, Version 2.0
   <LICENSE-APACHE> or
   <http://www.apache.org/licenses/LICENSE-2.0>,
 - or the MIT license
   <LICENSE-MIT> or
   <http://opensource.org/licenses/MIT>,

at your option.
~~~

### `simd-adler32-0.3.10/LICENSE.md`

~~~text
MIT License

Copyright (c) [2021] [Marvin Countryman]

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
~~~
