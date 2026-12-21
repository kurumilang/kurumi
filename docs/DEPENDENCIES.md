# Third-party notices · distribution draft

**PA-B attribution record.** See the [distribution inventory](LICENSE-INVENTORY.md) and [notice index](../THIRD-PARTY-NOTICES.md) for the Ubuntu draft. Arch observations below are historical and do not identify Ubuntu inputs. This inventory covers all 45 registry entries in the production Cargo.lock, including build dependencies. Recheck with `cargo metadata --locked --offline --format-version 1` and `cargo tree --locked --offline -e features` when updating the lock. No top-level NOTICE files were found in the cached registry packages. Preserve applicable source notices, license terms and modification notices in redistributions. Recheck bundled system libraries separately before distribution.

Use the included [Apache 2.0 text](../LICENSE-APACHE) for the dual-license Apache option and alongside the LLVM exception below. The legacy fnv manifest spells the dual choice with a slash. The Unicode data terms apply in addition to the Apache choice for unicode-ident. The additional texts below come from the locked crate sources. This inventory does not certify a distribution or replace security review.

- **(MIT OR Apache-2.0) AND Unicode-3.0** — unicode-ident 1.0.27.
- **Apache-2.0 WITH LLVM-exception** — cranelift-assembler-x64 0.138.1, cranelift-assembler-x64-meta 0.138.1, cranelift-bforest 0.138.1, cranelift-bitset 0.138.1, cranelift-codegen 0.138.1, cranelift-codegen-meta 0.138.1, cranelift-codegen-shared 0.138.1, cranelift-control 0.138.1, cranelift-entity 0.138.1, cranelift-frontend 0.138.1, cranelift-isle 0.138.1, cranelift-module 0.138.1, cranelift-object 0.138.1, cranelift-srcgen 0.138.1, regalloc2 0.15.4, target-lexicon 0.13.6, wasmtime-internal-core 51.0.1.
- **Apache-2.0 or MIT** — allocator-api2 0.2.22, anyhow 1.0.105, arbitrary 1.5.0, bumpalo 3.20.4, cfg-if 1.0.5, crc32fast 1.5.6, equivalent 1.0.3, fnv 1.0.7, gimli 0.33.0, hashbrown 0.16.1, hashbrown 0.17.2, heck 0.5.0, indexmap 2.15.0, log 0.4.35, object 0.40.0, proc-macro2 1.0.107, quote 1.0.47, rustc-hash 2.1.4, serde 1.0.230, serde_core 1.0.230, serde_derive 1.0.230, smallvec 1.16.6, stable_deref_trait 1.2.1, syn 3.0.10.
- **MIT** — libm 0.2.16.
- **Unlicense OR MIT** — memchr 2.8.4.
- **Zlib** — foldhash 0.2.0.

The 0.1.0-alpha.1 source inventory matches all 45 locked package names and versions. The cached LLVM exception, foldhash, memchr and Unicode notices were checked against the texts below. The libm section retains the upstream notices and references LICENSE-APACHE for the common license body. For the current notice set include this entire file, the [compiler-rt license](LICENSE-compiler-rt.txt), [LGPL 2.1](LICENSE-LGPL-2.1.txt) and both project licenses together. Use Apache-2.0 for the Apache/MIT choice in upstream libraries and MIT for memchr. This selection does not change Kurumi’s dual license. Reconcile against each final artifact before shipping.

## LLVM exception

~~~text
--- LLVM Exceptions to the Apache 2.0 License ----

As an exception, if, as a result of your compiling your source code, portions
of this Software are embedded into an Object form of such source code, you
may redistribute such embedded portions in such Object form without complying
with the conditions of Sections 4(a), 4(b) and 4(d) of the License.

In addition, if you combine or link compiled forms of this Software with
software that is licensed under the GPLv2 ("Combined Software") and if a
court of competent jurisdiction determines that the patent provision (Section
3), the indemnity provision (Section 9) or other Section of the License
conflicts with the conditions of the GPLv2, you may retroactively and
prospectively choose to deem waived or otherwise exclude such Section(s) of
the License, but only in their entirety and only with respect to the Combined
Software.
~~~

## foldhash

~~~text
Copyright (c) 2024 Orson Peters

This software is provided 'as-is', without any express or implied warranty. In
no event will the authors be held liable for any damages arising from the use of
this software.

Permission is granted to anyone to use this software for any purpose, including
commercial applications, and to alter it and redistribute it freely, subject to
the following restrictions:

1. The origin of this software must not be misrepresented; you must not claim
    that you wrote the original software. If you use this software in a product,
    an acknowledgment in the product documentation would be appreciated but is
    not required.

2. Altered source versions must be plainly marked as such, and must not be
    misrepresented as being the original software.

3. This notice may not be removed or altered from any source distribution.
~~~

## memchr

~~~text
The MIT License (MIT)

Copyright (c) 2015 Andrew Gallant

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
~~~

## unicode-ident

~~~text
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
~~~

## libm

~~~text
rust-lang/libm as a whole is available for use under the MIT license:

------------------------------------------------------------------------------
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
------------------------------------------------------------------------------

As a contributor, you agree that your code can be used under either the MIT
license or the Apache-2.0 license:

------------------------------------------------------------------------------
[Apache License, Version 2.0 reproduced in LICENSE-APACHE]

   APPENDIX: How to apply the Apache License to your work.

      To apply the Apache License to your work, attach the following
      boilerplate notice, with the fields enclosed by brackets "[]"
      replaced with your own identifying information. (Don't include
      the brackets!)  The text should be enclosed in the appropriate
      comment syntax for the file format. We also recommend that a
      file or class name and description of purpose be included on the
      same "printed page" as the copyright notice for easier
      identification within third-party archives.

   Licensed under the Apache License, Version 2.0 (the "License");
   you may not use this file except in compliance with the License.
   You may obtain a copy of the License at

       http://www.apache.org/licenses/LICENSE-2.0

   Unless required by applicable law or agreed to in writing, software
   distributed under the License is distributed on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
   See the License for the specific language governing permissions and
   limitations under the License.
------------------------------------------------------------------------------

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
~~~

### Additional libm source notices

The following notices accompany the libm 0.2.16 math sources. Retain them even when the linker removes particular routines. For the MIT-licensed CORE-MATH cbrt port, apply the MIT text above with the following attribution.

~~~text
Copyright (c) 2021-2022 Alexei Sibidanov.
Ported to Rust in 2025 by Trevor Gross.
~~~

FreeBSD exp2 and exp2f

~~~text
Copyright (c) 2005 David Schultz <das@FreeBSD.ORG>
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR AND CONTRIBUTORS ``AS IS'' AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED.  IN NO EVENT SHALL THE AUTHOR OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
SUCH DAMAGE.
~~~

Sun Microsystems routines

~~~text
Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.

Developed at SunPro, a Sun Microsystems, Inc. business.
Permission to use, copy, modify, and distribute this
software is freely granted, provided that this notice
is preserved.

Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.

Developed at SunSoft, a Sun Microsystems, Inc. business.
Permission to use, copy, modify, and distribute this
software is freely granted, provided that this notice
is preserved.

Copyright (C) 2004 by Sun Microsystems, Inc. All rights reserved.

Permission to use, copy, modify, and distribute this
software is freely granted, provided that this notice
is preserved.

Copyright 2004 Sun Microsystems, Inc.  All Rights Reserved.

Permission to use, copy, modify, and distribute this
software is freely granted, provided that this notice
is preserved.
~~~

## Embedded Rust library

The compiler contains the Kurumi static runtime. Retain these notices with the compiler and evaluate them for applications linked with that runtime. This section supplements the Cargo inventory.

- Rust 1.100.1 standard library, including core, alloc, std, panic_abort, unwind and support crates. Copyright The Rust Project Developers ([contributors](https://thanks.rust-lang.org)). Apache-2.0 OR MIT unless otherwise indicated. See LICENSE-APACHE.
- Backtrace contributions. Copyright 2014 Alex Crichton and The Rust Project Developers. Apache-2.0 OR MIT.
- Standard library mpmc. Copyright 2019 The Crossbeam Project Developers and The Rust Project Developers. Apache-2.0 OR MIT.
- compiler_builtins 0.1.160 and LLVM-derived portions. Copyright 2003-2019 University of Illinois at Urbana-Champaign and The Rust Project Developers. The declared terms are `MIT AND Apache-2.0 WITH LLVM-exception AND (MIT OR Apache-2.0)`. Select Apache-2.0 for the final choice. Retain the MIT notice below, LICENSE-APACHE and the LLVM exception above.
- The observed library also contains addr2line 0.27.1, adler2 2.0.1, cfg-if 1.0.4, gimli 0.34.0, hashbrown 0.17.1, libc 0.2.189 (Rust crate), memchr 2.8.3, miniz_oxide 0.9.1, object 0.39.1 and rustc-demangle 0.1.28. The MIT notice above for memchr covers both observed versions. The PA-B review records the distribution source and vendor checksums. See the [Rust library report](../licenses/Rust-1.100.1-library.html) for upstream notices.

For the ten distribution versions above, select Apache-2.0 where offered, including the Rust libc crate (Copyright The Rust Project Developers), and MIT for memchr. This choice does not cover separately licensed source fragments or system libc. Recheck component notices if the release toolchain or patches change.

### Rust and optimized builtins

The compiler carries Rust runtime objects including LLVM compiler-rt builtins (Apache-2.0 WITH LLVM-exception). The reviewed Arch Rust 1:1.100.1-2 build includes compiler-rt 23.1.7-2 for x86-64. Its license text also matches the earlier 23.1.5-1 input. Include the notice with the compiler even if a particular generated application discards the builtins. Preserve the [full compiler-rt license](LICENSE-compiler-rt.txt), including legacy University of Illinois/NCSA and MIT attribution. Review separate source notices before release. The following text is from Rust 1.100.1 LICENSE-MIT.

~~~text
Copyright (c) The Rust Project Contributors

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

### Rust core Unicode data

Separate from the unicode-ident notice. Reproduced from the installed Rust library license set.

~~~text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2024 Unicode, Inc.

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
~~~

## Linux startup and runtime objects

The Linux compiler and the observed generated programs use the host GNU C Library (glibc) and dynamic loader. GNU libc and its use are covered by the [GNU Lesser General Public License, version 2.1](LICENSE-LGPL-2.1.txt) or later, subject to file-specific terms. Copyright Free Software Foundation, Inc. No copy of the shared library or loader is included in the proposed archive.

In the historical PA-B Arch environment, the x86-64 startup sources at [a19add984c22](https://forge.sourceware.org/glibc/glibc-mirror/commit/a19add984c222ca8da3a788990126a05e358b97f) include start.S (2001–2026), crti.S and crtn.S (2012–2026), and csu/abi-note.c (1997–2026), Copyright Free Software Foundation, Inc. Each permits linking its compiled form and distributing the resulting program. This additional permission does not cover separate distribution of those objects, unrelated library code or every modified version.

For the shared-library route under LGPL 2.1 section 6(b), retain this notice and license, use a replaceable system library and permit modification for the user's own use and reverse engineering for debugging those modifications. If the program displays copyright notices, include the library notice and license reference there. Reassess source delivery, relinking and applicable terms for static linkage, bundled or modified libraries, or different startup objects.

Redistributors of generated programs should inventory their actual runtime, startup objects, user dependencies and system libraries. Carry applicable Kurumi, Rust, compiler-rt, GCC and glibc terms with the program. Compiler-only dependencies do not automatically travel with generated code. Check the artifact and the host toolchain before omitting notices.

## GCC runtime components in generated programs

The GCC 16 example below describes the PA-B Arch link only. See the distribution inventory for the GCC 11 and shared libgcc 12 distinction.

GCC 16.2.1 runtime sources, Copyright (C) Free Software Foundation, Inc. The observed startup objects correspond to [crtstuff.c](https://github.com/gcc-mirror/gcc/blob/d564253eb6c859e266d3cae18e82fb4db9a88316/libgcc/crtstuff.c) (1991–2026). Both sample application maps also include libgcc_eh.a members from unwind-dw2.c (1997–2026) and unwind-dw2-fde-dip.c (2001–2026), with unwind-dw2-fde.c (1997–2026). These source files state GPL-3.0-or-later with the GCC Runtime Library Exception 3.1. Review [GPLv3](https://www.gnu.org/licenses/gpl-3.0.html) and the compilation conditions for the actual objects. The exception permits distribution of combinations with independent modules under other terms only when its conditions, including eligible compilation of all target code, hold. It does not cover a separate distribution of the runtime library. If it cannot be relied on, resolve GPL licensing and corresponding source duties before distributing the affected combination.

~~~text
GCC RUNTIME LIBRARY EXCEPTION

Version 3.1, 31 March 2009

Copyright (C) 2009 Free Software Foundation, Inc. <http://fsf.org/>

Everyone is permitted to copy and distribute verbatim copies of this
license document, but changing it is not allowed.

This GCC Runtime Library Exception ("Exception") is an additional
permission under section 7 of the GNU General Public License, version
3 ("GPLv3"). It applies to a given file (the "Runtime Library") that
bears a notice placed by the copyright holder of the file stating that
the file is governed by GPLv3 along with this Exception.

When you use GCC to compile a program, GCC may combine portions of
certain GCC header files and runtime libraries with the compiled
program. The purpose of this Exception is to allow compilation of
non-GPL (including proprietary) programs to use, in this way, the
header files and runtime libraries covered by this Exception.

0. Definitions.

A file is an "Independent Module" if it either requires the Runtime
Library for execution after a Compilation Process, or makes use of an
interface provided by the Runtime Library, but is not otherwise based
on the Runtime Library.

"GCC" means a version of the GNU Compiler Collection, with or without
modifications, governed by version 3 (or a specified later version) of
the GNU General Public License (GPL) with the option of using any
subsequent versions published by the FSF.

"GPL-compatible Software" is software whose conditions of propagation,
modification and use would permit combination with GCC in accord with
the license of GCC.

"Target Code" refers to output from any compiler for a real or virtual
target processor architecture, in executable form or suitable for
input to an assembler, loader, linker and/or execution
phase. Notwithstanding that, Target Code does not include data in any
format that is used as a compiler intermediate representation, or used
for producing a compiler intermediate representation.

The "Compilation Process" transforms code entirely represented in
non-intermediate languages designed for human-written code, and/or in
Java Virtual Machine byte code, into Target Code. Thus, for example,
use of source code generators and preprocessors need not be considered
part of the Compilation Process, since the Compilation Process can be
understood as starting with the output of the generators or
preprocessors.

A Compilation Process is "Eligible" if it is done using GCC, alone or
with other GPL-compatible software, or if it is done without using any
work based on GCC. For example, using non-GPL-compatible Software to
optimize any GCC intermediate representations would not qualify as an
Eligible Compilation Process.

1. Grant of Additional Permission.

You have permission to propagate a work of Target Code formed by
combining the Runtime Library with Independent Modules, even if such
propagation would otherwise violate the terms of GPLv3, provided that
all Target Code was generated by Eligible Compilation Processes. You
may then convey such a combination under terms of your choice,
consistent with the licensing of the Independent Modules.

2. No Weakening of GCC Copyleft.

The availability of this Exception does not imply any general
presumption that third-party software is unaffected by the copyleft
requirements of the license of GCC.
~~~
