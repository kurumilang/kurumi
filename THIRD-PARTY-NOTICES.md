# Kurumi v0.1.0 Alpha · Third-party notices

**Draft for 0.1.0-alpha.1, x86_64-unknown-linux-gnu.** Distribution clearance is pending. This index travels with the [project license](LICENSE), [MIT](LICENSE-MIT), [Apache 2.0](LICENSE-APACHE), [inventory](docs/LICENSE-INVENTORY.md), [attribution texts](docs/DEPENDENCIES.md) and all files linked below. The inventory includes build and optional inputs for transparency. Inclusion of a notice does not imply shipment of every component it describes.

## Source and compiler

The proposed source package includes Kurumi code and a Cargo lockfile. It does not vendor registry sources, a Rust toolchain or the Ubuntu sysroot. Recipients who add dependencies to a source bundle must review the actual sources, retain their notices and identify changes.

The compiler uses Cranelift and other Rust crates. Retain the Apache license and [LLVM exception](licenses/LLVM-exception.txt) for the applicable packages, including generated material where covered. Preserve relevant copyright, attribution, patent and trademark notices in any redistributed source, mark changed files and retain applicable NOTICE content. The exception has limited conditions. It does not confer a general exemption for the compiler.

The [attribution texts](docs/DEPENDENCIES.md) include the memchr MIT notice, foldhash Zlib terms, Unicode notices and additional math source credits. Keep the [complete libm text](licenses/libm-0.2.16.txt) as well. Do not misrepresent origin. Mark altered Zlib sources plainly and retain their notice. Carry applicable Unicode copyright and permission notices with copies or accompanying documentation.

## Rust and embedded runtime

The Linux compiler includes linked Rust code, Kurumi C support as source bytes and a static Kurumi runtime archive. The archive itself carries Rust library objects, including compiler_builtins. Retain the [Rust 1.100.1 library notices](licenses/Rust-1.100.1-library.html), [compiler-rt terms](docs/LICENSE-compiler-rt.txt), LLVM exception and applicable MIT, Apache, Unicode and legacy notices. The Rust report covers additional platforms and optional code. The Rust libc crate is distinct from GNU libc.

## Linux libraries and startup code

This compiler and the tested applications use the system GNU C Library and dynamic loader. GNU libc is covered by the [GNU Lesser General Public License, version 2.1](docs/LICENSE-LGPL-2.1.txt) or later, subject to file-specific terms. See the [Ubuntu libc6 notices](licenses/Ubuntu-libc6.txt). Preserve user replacement with a compatible modified library. Permit modification for the user's own use and reverse engineering for debugging those modifications. Keep this notice and the LGPL text. Any displayed copyright notices must include the required library attribution and license reference. Verify the applicable linking route before distribution.

The compiler depends on the system shared GCC runtime. Startup files and linked runtime code require separate treatment. See [GCC 11 notices](licenses/Ubuntu-gcc-11-base.txt), [shared libgcc notices](licenses/Ubuntu-libgcc-s1.txt), [GPLv3](licenses/GPL-3.0.txt) and the [GCC Runtime Library Exception 3.1](licenses/GCC-exception-3.1.txt). The exception applies only to covered files and eligible combinations. No compiler, linker, sysroot or standalone system library is bundled as a separate tool.

## Redistributing generated applications

Review the actual executable, host toolchain and selected runtime objects. Preserve Kurumi licensing for included Kurumi code and carry applicable Rust, C support, builtins, GCC and libc terms. The tested driver requests static libgcc. A dynamic dependency list alone cannot identify static contributions. Compiler-only crates do not automatically become obligations of the generated program. Include relevant support notices even when distributing without the compiler. Recheck any different linker, library version, target, modified library or bundled dependency.

Do not rely on this draft as permission to ship. Resolve the [open source and relinking questions](docs/LICENSE-INVENTORY.md#distribution-holds) for the exact deliverables.
