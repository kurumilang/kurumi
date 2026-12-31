# PA-C · Linux x86-64 GNU validation

**[PA-C accepted by Niri (@0xniri)](#final-acceptance) on 2026-12-20 for e2a20ac.**

Original C1 through C5 container results below describe the accepted **pre-remediation** candidate only. For the corrected candidate see [replacement results](#replacement-c5-portability). Do not run the VM recipe against the old compiler or payload. The [release contract](RELEASE.md#clean-host-matrix) remains in force.

**C1 complete on 2026-12-20.** Owner accepted C1 and authorized C2 including debug and release workspace tests. The C1 evidence manifest `c1.sha256` has SHA-256 `35c1c6896f014b37c34c8120b9fcdbac052a66f38d79eb8a93eed2b0e4f25727`. These local checksums record observations, not signed attestations.

## Frozen inputs

Git archive of `16794dc2994e89e5b10d9f9027d4c0bdf8151628` (tree `ce6fb73a91d2d470a66cef498dd7817c9f2e1852`). Regenerated the archive byte for byte. Verified all 104 extracted files and Git owner-execute bits. The private extraction masks group and other permissions. Uncommitted changes, .git, build outputs and developer caches are absent. Archive SHA-256 `257c9b9a8859d4a419cd40af963b60de9bc3d6647427e295ed633af594490eef`. Cargo.lock SHA-256 `1d9a322f8d1386c0ac289ae9aed97a0efa10e26edd13c79f53ff6525538e2265`.

Docker Official Images under docker.io/library, acquired sequentially on 2026-12-19. Debian uses the 12-slim tag. For reuse select the platform digest, never resolve a floating tag again.

| Base | libc6 | libgcc-s1 | OCI index | linux/amd64 manifest |
|---|---|---|---|---|
| ubuntu:22.04 | 2.35-0ubuntu3.19 | 12.3.0-1ubuntu1~22.04.5 | `sha256:f8094bc50f643efc04935a4bc01e4050c7e117cfaefc6653c8215aa876f7762f` | `sha256:9040fa528ca1bf83869d9572c53fa2047335e980ac5606774b369d3363d97591` |
| ubuntu:24.04 | 2.39-0ubuntu8.13 | 14.2.0-4ubuntu2~24.04.2 | `sha256:b70dd3c4c01054b2d52f59986b17a9b070612a0a8eee1bc8a8dde885bd120e18` | `sha256:2cdbdced2e493da98397988c0b9d4da21e8d4e4294a9bda51ee17d2df95e246a` |
| debian:12 | 2.36-9+deb12u15 | 12.2.0-14+deb12u1 | `sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c` | `sha256:89752e4ca018819124905ecbc6990f385c0e2aab3b7cf7ccb104d7ad3fc5ab5b` |

The owner fetched the registry metadata and images via HTTPS. Verified the index digest, unique amd64 descriptor, child size and digest, Podman identity, stored manifest and config bytes. Each images/ subdirectory contains pin.json, index.json, amd64.json, identity.txt, base.txt and SHA256SUMS. Trust starts at the host CA bundle (host.txt) and Docker Hub library namespace. Digest checks bind bytes to the selected registry response. No independent publisher signature or reproducible image build is claimed.

## Verified prepared environments

The owner prepared each role sequentially. Private networking was used during provisioning. The source layer includes only the frozen project input and a dedicated locked fetch alongside the installed tools. Offline read-only probes used UID/GID 10001, no capabilities and no new privileges. The native layer lacks Cargo, rustc and Kurumi on PATH. The runtime base also lacks cc and gcc. No build target existed in the source snapshot.

| System | GCC / binutils | Native manifest SHA-256 | Source manifest SHA-256 |
|---|---|---|---|
| ubuntu-22.04 | 11.4.0-1ubuntu1~22.04.5 / 2.38-4ubuntu2.14 | `7f3412f0bca7396ae4c2c286a4cf41ef70943c9df6f30db7d05293fe4b8f748d` | `49b3915e4c6e20b3ae7650aade7cc323200f486180b462d277a91703f73ff3a9` |
| ubuntu-24.04 | 13.3.0-6ubuntu2~24.04.2 / 2.42-4ubuntu2.12 | `40cd973f79d79466bafaeba2a40892640f614f003b32b9639c4780a4b378d1fb` | `7e17028302a4c247a5c33c6bae87118be54a36ccfe70722197b30abed800741b` |
| debian-12-slim | 12.2.0-14+deb12u1 / 2.40-2 | `820fc1ee25ebb473850508b43973a54dd0e5df4c8cdad0bead38e6a6e3e7cc4f` | `72504f31a633bab52456c92a6c830f56558d8de88572f0508db7191f6b5208e0` |

Each images/<system>/prepared.sha256 covers the IDs, inspections, logs, inventories and checks. Rehashed all nine stored manifests and configurations, checked parent layer prefixes and build log identities. No independent filesystem layer rebuild. Native and source dpkg inventories match, including libc6-dev at the listed libc6 version. apt-trust.txt records image keyring hashes and 11 InRelease checks (4/4/3, all gpgv exit 0 with valid signatures). These are retained results, not a replay of discarded APT indexes.

Reverified the Rust 1.100.1 channel signature against fingerprint `108F66205EAEB0AAA8DD5E1C85AB96E6FA1BE5FE` and checked rustc, rust-std and cargo archives against that manifest. Each rust.txt reports x86_64-unknown-linux-gnu rustc 20ddd0171, LLVM 23.1.5, Cargo 3acc79c0c and the expected source and lock digests. Each crates.sha256 matches all 45 registry entries exactly. No host Cargo cache or repeated downloads used.

## C2 · Source builds and compiler evidence

Niri (@0xniri) ran the verified helpers sequentially on 2026-12-20, 02:47:07–02:53:04 UTC (357 s). Evidence under `c2.CNA0HSsU/` relative to the C1 root. Top-level SHA256SUMS digest `73ff74e6a8553564a3c92f9e7586da4211fe75342aaca2c1b10086d0616cdcc7`. Verified that manifest, all three nested manifests, C1 identities and the pinned helper manifest `919972966a0cec3b1b733e2cdd47a3a5b2e96d4011d9095d03f316304bf3b1f5`. This was a local evidence review without a second build.

Exact invocation and container settings are preserved in c2.sh and c2-row.sh. Each disposable container started without target/, offline as UID 10001 with no host mounts. Two Cargo jobs and two test threads. Per system see results/commands-exit-ns for exact commands, statuses and nanoseconds, results/inputs for environment and before/after hashes. Identical dependency trees. All 30 commands, three starts and three containers exited 0. Version and help matched. Both profiles used `cargo test --workspace --locked --offline -j 2 --no-fail-fast` (release adds `--release`). Counted individual successes and 19 harness summaries per profile. No failures, ignored or filtered tests.

| Build system | Build / debug test / release test (s) | Passed debug / release | Row (s) | Max sampled RSS (MiB) | Disk after copy (GiB) |
|---|---|---|---|---|---|
| Ubuntu 22.04 | 63.15 / 37.19 / 14.81 | 132 / 132 | 119 | 1601.6 | 7.118 |
| Ubuntu 24.04 | 62.02 / 36.42 / 14.51 | 132 / 132 | 116 | 1732.4 | 7.267 |
| Debian 12 Slim | 62.59 / 36.22 / 15.28 | 132 / 132 | 116 | 1555.1 | 7.389 |


| Preserved compiler relative to C2 | SHA-256 | Highest strong / weak GLIBC import |
|---|---|---|
| ubuntu-22.04/kurumi (C3 candidate) | `83d58c25a7520745dd7224255988c3b49d14e95325f22b10b3e95d7126eaa3a5` | 2.34 / 2.30 |
| ubuntu-24.04/kurumi | `9c1d92fef07864a0eb35f6053082df0793e66fcfa39d296df903e0fc01988f31` | 2.34 / 2.39 |
| debian-12-slim/kurumi | `9118a295ee8b62cbd789eb50c51879a27443f00c7056f735c772fcd241c42a0a` | 2.34 / 2.30 |

Each copied executable matches its in-container digest. Different build hosts are not PA-D reproducibility trials. Direct inspection of all three shows ELF64 x86-64 PIE, interpreter /lib64/ld-linux-x86-64.so.2, NEEDED libc.so.6, libgcc_s.so.1 (through GCC_4.2.0) and ld-linux-x86-64.so.2. GNU_RELRO with BIND_NOW, RW stack, no writable executable load segment, TEXTREL, RPATH or RUNPATH. Each has 7,704 RELATIVE, 121 GLOB_DAT and two JUMP_SLOT relocations. Strong imports include __libc_start_main@GLIBC_2.34. Ubuntu 24.04 pidfd_spawnp and pidfd_getpid are weak, with a weak GLIBC_2.39 version need. These observations establish neither a working fallback nor a supported minimum.

All three shared kernel 7.3.9-arch1-1 and identical CPU flags including AVX2 and AVX-512. No GNU ISA floor note observed. AVX instructions in the recorded disassemblies occur in crc32fast 1.5.6 specialized functions. The checksum-matched crate source gates these paths by runtime feature detection. No explicit native CPU tuning in the recipe. Baseline CPU execution and other kernels remain unverified.

## C3 · Same prebuilt compiler, basic CLI and native prerequisites

Use only the preserved Ubuntu 22.04 compiler above. No rebuild, stripping or relinking. Check its hash at the source before and after transfer, inside the destination before use and after execution. Keep all failed rows. The owner split the previous proposal into three separate phases.

**Arch reference passed.** Evidence in `c3-arch.DV5SqWfY/`, SHA256SUMS digest `1933faa5c3097e0b2b7a6f69709048bad947a02b3134f8dd09d7d37e76d53928`. The row helper ran under env -i with private HOME and TMPDIR in the Arch sandbox, kernel 7.3.9-arch1-1, glibc 2.44, GCC 16.2.1 and binutils 2.47. Host tools remain installed. This row cannot establish clean-host independence. Loader --list resolved the compiler's libc and libgcc_s under /usr/lib and the smoke program's libc. Version, help, check, format, formatted check, build, direct execution and run exited 0. The unformatted check returned 1 without rewriting. Both executions printed `Kurumi` and LF. Generated SHA-256 `8ac7043a2d3403d290c00b7633da69fffd4676be4f3a693a9808a7cdecca8c08`.

**Clean execution passed.** On 2026-12-20 Niri (@0xniri) ran the verified helper outside the sandbox. Evidence in `c3.q6s8g7Ml/`, SHA256SUMS digest `3b4e85c4f950ed20c6a1a96be4fcd99ccc894e9119771da9d8f20ae80ee138c3`. Helper manifest digest `f815a7739c57acaf4c6e9851410f1bbf448bc6a4ad4e9d8c57eba56c7995e2c1`. Seven seconds elapsed, final evidence root 4,519,325,696 bytes. Boot and empty container list checks passed. The Podman log was empty.

Verified all six manifests, C1 image identities and package lists, candidate hashes before and after each transfer and inside each container before and after use. Sequential offline UID 10001 containers had no bind mounts or developer caches. Only the C2 Ubuntu 22.04 candidate was copied in. The helper supplied the fixture. All 57 recorded statuses matched expectations, including the negative checks. No rebuild of the compiler.

| System | glibc | Base checks | Native checks | Local debug program SHA-256 |
|---|---|---|---|---|
| Ubuntu 22.04 | 2.35 | 8/8 | 11/11 | `045ad668a1c0fc519f41b9a56eeb8f09a26b889bd4c3ef9564c81ca8fa49ef5a` |
| Ubuntu 24.04 | 2.39 | 8/8 | 11/11 | `95218caeed2cd10a57217da0b7665051dffe89b74c13d4b760671c5040d3495c` |
| Debian 12 Slim | 2.36 | 8/8 | 11/11 | `2e5240d4af1a69aac1cfa1cb37565ee714417b643067414e8d131c0984f0a17f` |

The loader resolved libc.so.6 and libgcc_s.so.1 for the compiler. All rows passed version, help, check, fmt and formatted check. Unformatted check returned 1 without writing. On bases without Rust, Cargo or a C compiler, build returned 2 naming /usr/bin/cc and left no executable. Native rows needed no Rust, Cargo or compiler sources. Build succeeded, the smoke program resolved libc.so.6, and direct execution and run both returned 0 with exactly `Kurumi` and LF. See each row's results/commands, identity, packages and per-command output files. Execution on glibc 2.35 is demonstrated for this scope only. No minimum kernel, CPU or universal glibc claim.

## C4 · Behavior on three native images

Niri (@0xniri) ran the checksum-pinned helper outside the sandbox on 2026-12-20, 03:43:12–03:43:30 UTC. Evidence: `c4.8HfFA3Gq/`. Top-level SHA256SUMS digest `69feea60f8f88e30be0483958e25bd923885aabbfdad4352bce52f1c17bb9e58`. Helper manifest digest `c479b99e529ee29c6d80c5eaf12d50cc9fc9ef50183c0aefe29b4f32d16adcfb`. Verified the manifests, pinned native identities, fixture inputs, source and destination candidate checks and recorded results without replaying the matrix.

The helper reuses the frozen candidate and C1 native images sequentially without networking or host mounts. It checks the candidate before and after transfer and execution. Each invocation has a 20 s timeout with a two-second kill grace. Each row limits address space to 1 GiB per process, bounds file size and disables core dumps. Retain the 40 GiB operational stop threshold. No binary crosses distribution boundaries except the compiler.

- c4-fixtures.py extracts or reconstructs cases from the frozen examples and CLI tests outside the repository. Each environment expects 20 cases built and executed locally in both profiles, six formatter commands and 17 negative probes (103 commands). No ELF byte-identity requirement across toolchains.
- Compare exact expected output bytes and exit codes including NUL, UTF-8, eight checked arithmetic failures and two module fault paths. Successful pressure and controlled exhaustion share the 25-doubling prefix from native_heap_pressure_and_live_input_exhaustion. Require the success marker before the additional allocation fails with status 70. This tests observable behavior without measuring collector internals.
- Verify CRLF, comments and formatter idempotence, syntax golden output, semantic and import diagnostics, visibility, permissions, symlinks, hard-link aliases and invalid paths. Compare source directory entries, modes, links and readable contents before and after probes, excluding the intentional formatted replacement and recorded executable creation. Check the denied file again after restoring its permissions.
- Compare raw stdout, stderr, statuses, formatted text and filesystem records across hosts using identical relative paths without normalization. Keep generated program hashes separately. Investigate every discrepancy including non-fatal differences.

### Observed C4 results

| Native image | Commands matching expectations | Local program executions | Row time | Disk sample before removal (bytes) |
|---|---:|---:|---:|---:|
| Ubuntu 22.04 | 103/103 | 20 debug + 20 release | 5 s | 4,812,795,904 |
| Ubuntu 24.04 | 103/103 | 20 debug + 20 release | 5 s | 4,846,051,328 |
| Debian 12 Slim | 103/103 | 20 debug + 20 release | 5 s | 4,850,778,112 |

Per row, 64 successes, 11 expected diagnostic exits (1), six expected I/O rejections (2) and 22 controlled runtime failures (70). All 120 program executions matched their fixture bytes and status. The pressure case printed `collected` and succeeded. The exhaustion case printed the marker and reported heap exhaustion at byte 203. No timeout or unexpected failure. The three raw directories matched byte for byte without normalization (363 files each). All 57 before/after pairs per row matched. Final evidence-root usage was 4,523,642,880 bytes. No peak memory measurement.

No behavioral discrepancies observed. Each of the 40 case/profile pairs had three distinct executable SHA-256 values across build hosts. Only hashes were retained after local execution. The cause is unverified. This does not establish binary reproducibility or cross-host portability. C5 regenerated a selected subset.

## C5 · Generated ELF portability

On 2026-12-20 the owner ran `c5.sh` and the targeted `c5-negative.sh` continuation. Preserve `c5.Hig4ehmq/` (original including failure), `c5-negative.hUIXrbab/` and `c5-review/`. From the C1 root verify `sha256sum --quiet -c c5-review/SHA256SUMS` after checking its SHA-256 `69ee9d08dffa4dcf35fad8051d31d9599d77d2e938ce5f9eb76cfa589cd5b0a8`. The review manifest is a local observation. Original and continuation helper manifest digests are `7b949e7c9c2b95ed996013235ff1eeb099de3d3ffde0e1d344704e972133cf2d` and `82895af4ab4617b8815519b3884f7f1f9b819366229b65303d9cbe392a3f8c64`.

Sequential offline producers used the unchanged C2 Ubuntu 22.04 compiler. Seven C4 cases (answer, factorial, modules, result, pressure, oom, faulta), both profiles. Each producer recorded hashes before export. Checked host copies and payload staging, then hashes before and after each destination run. Only the ELF payload and checksum file entered clean runtime images. Verified image identities and package inventories against C1, including absence of build tools and development headers. Per process limits were 1 GiB address space and 20 s invocation timeout plus 2 s grace. Largest recorded C1-root sample was 5,688,999,936 bytes. No peak RAM measurement.

| Producer → runtime | Ubuntu 22.04 | Ubuntu 24.04 | Debian 12 Slim | Highest strong / weak GLIBC symbols | RELRO |
|---|---:|---:|---:|---|---|
| Ubuntu 22.04 | 14/14 | 14/14 | 14/14 | 2.34 / 2.34 | Full |
| Ubuntu 24.04 | 14/14 | 14/14 | 14/14 | 2.35 / 2.34 | Full |
| Debian 12 Slim | 14/14 | 14/14 | 14/14 | 2.35 / 2.34 | Partial |

Rechecked all 126 loader and program results against the fixture oracle, including exact stdout, stderr and exit 70 for exhaustion and module division failure. See matrix.tsv, runtime-*/results and c5-review/check.py. All 42 producer hashes matched their C4 counterparts. Repeated observations with the same inputs do not satisfy PA-D independent reproducibility.

### ELF differences and support boundary

- All 42 ELF64 x86-64 PIEs request /lib64/ld-linux-x86-64.so.2 and need libc.so.6 and ld-linux-x86-64.so.2. No dynamic strong or weak GCC version imports, libgcc_s dependency, executable stack, W+X load segment, TEXTREL, RPATH or RUNPATH. This differs from the compiler, which needs libgcc_s. No sampled output needs glibc newer than 2.35. All ran on 2.35. This evidence covers the tested packages and programs, not arbitrary future toolchains.
- The newer two producers contain a call from _Unwind_Find_FDE to _dl_find_object@GLIBC_2.35. Ubuntu 22.04 lacks that import. The static GCC support libraries differ by hash. No per-object link map was captured here to attribute every byte to a particular archive member.
- GNU_RELRO is present throughout. Ubuntu links show BIND_NOW. Debian retains .got.plt without NOW. The recorded GCC driver expansions show Ubuntu adds -z now and -z relro, Debian does not. These are dry runs with equivalent flags, not linker traces. Track Debian's weaker binding policy for review before release. No flags changed.
- Producer inputs and startup/ show identical Scrt1.o, crti.o and crtn.o across Ubuntu versions but different Debian copies. crtbeginS.o and crtendS.o differ across all three. GCC .comment strings, code sizes, section layouts and build IDs differ. All 42 build IDs were distinct. Rust 1.100.1 metadata, debug sections and Rust source references remain subject to PA-D review. No stripping or patching. Exact contributions of individual toolchain changes remain unisolated.
- See inspection/ for headers, relocations, imports and disassembly. All declare x86-64-baseline. No AVX mnemonics identified in the generated programs. Each disassembly includes 30 TZCNT decodes. The encoding alone does not establish a BMI1 requirement or safe non-BMI1 behavior. The C2 compiler's dispatched CRC paths are separate. Shared CPU and kernel evidence cannot establish the deployment floor.

### Negative controls

C3 already verified missing cc. On Ubuntu 22.04, noexec TMPDIR, absent headers (inttypes.h), masked linker and masked procfs all returned 2 without publishing an executable. The procfs diagnostic says the existing probe cannot be read (ENOENT) without identifying procfs. This observation applies to the historical candidate. Repeat with the corrected diagnostic. An invalid libc provider passed explicitly to the loader was rejected with exit 127 on all three bases. This is a corrupt-library control, not an older-glibc trial.

The original header probe failed before startup (Podman 125, crun ENOSPC). OCI metadata shows tmpcopyup on a 1 MiB /usr/include tmpfs. Disabling copy-up with notmpcopyup succeeded at the same size. Preserve the inactive failed container identified by headers-ubuntu-22.04/container. The continuation allowed only that specific stopped container and ran only headers, linker and procfs. Do not prune it or bypass future preflight failures.

## Independent Ubuntu 22.04 VM validation

The offline test used a disposable guest with two virtual CPUs and 4 GiB RAM. Package provisioning ran separately from validation. The guest used no network or host shares during validation. The [Ubuntu image](https://releases.ubuntu.com/22.04/) signing fingerprint was `843938DF228D22F7B3742BC0D94AA3F0EFE21092`. See the [image verification guide](https://documentation.ubuntu.com/security/software-integrity/image-verification/) and [guest results](#replacement-vm-review).

| Input | SHA-256 |
|---|---|
| Host package transaction | `407b7cc4f0c4155a8befa7187ee5d6e6e1fa82d16a02efcb196348845ec940c6` |
| Host manifest | `7f787353221488590e5de5396dcc4f645d3bb2a5ba20513808d7d6ce9eb5ec4c` |
| Media manifest | `36032e624845a49b80d108573b57caa033e07ec90600244b7e3c4c81c199c6e7` |
| Ubuntu 22.04.5 server ISO | `9bc6028870aef3f74f4e16b900008179e78b130e6b0b9a140635434a46aa98b0` |
| C5 manifest | `a161fe0bee27e672350525c718f1101b10eac1f5126da7b828248ddb8cede40f` |
| Compiler | `1e3124a9a5460e6a66322c9167e887c9e4aa9db9de96bdaf565462f923806225` |
| Freeze manifest | `e689b070049b4e8adb0de8859aac2026146a377f472d037c6cd3b5bfb85a991a` |

## Local remediation evidence

Local Arch workspace verification on 2026-12-20. SHA-256 of SHA256SUMS `3d1c39712ae3646ba342c77e6a63a5834329535cec102937446366c3690a9684`. Includes the CLI patch, input digests, command logs, namespace probes and readelf reports. These local binaries are not release candidates.

The new RELRO regression failed before the patch (GNU_RELRO without NOW). The original Ubuntu candidate with an empty /proc reported an existing input as missing. After correction four focused tests passed. An initial multiple-filter Cargo invocation was rejected before running tests and corrected. Formatting, locked offline workspace check, Clippy with warnings denied, debug and release tests (134 passed per profile, zero failed, ignored or filtered) and release build passed.

For both compiler profiles and both generated profiles, readelf confirmed PIE, BIND_NOW, RW stack, no executable writable loads, TEXTREL or embedded search paths. The GOT and all 55 inspected JUMP_SLOT/GLOB_DAT locations per probe were within GNU_RELRO. With /proc empty in a local mount namespace, check, fmt, build and run each reported the /proc/self/fd requirement and exited 2. Normal missing entry remained 2, missing import K1107/1. Permission denial, symlink components, duplicate file identity and pinned snapshot regressions passed. Clean Debian and replacement-container behavior still need verification.

## Independent review disposition

Independent review returned CONDITIONAL PASS on the original corrections, as reported by the owner. No CRITICAL, HIGH or MEDIUM findings. The reviewer verified 61/61 evidence entries, 4/4 focused tests and both fixes on Arch. Niri (@0xniri) accepted D-1 through D-3 locally and conditionally accepted D-4 and D-5 as scope limitations. Neither limitation has been eliminated. The follow-up checks are local.

Preserve the parent manifest above and its supplement (85 entries, SHA-256 of SHA256SUMS `fec4218ed3d967bae811993638ad04245b61ef896eb1f3e6e02552c4d45e6373`). Check each manifest from its own directory. The supplement binds the parent digest, CLI diff, inputs, test logs, local compiler ELF reports, controls and package preview. Both local CLI hashes still match the parent. Five focused tests passed. Clippy initially rejected err().expect() in a test. After using expect_err(), fmt, check, strict Clippy and locked offline workspace tests passed (135 per profile, none skipped).

- **D-1.** The native regression now checks the complete GOT, any .got.plt and each eight-byte JUMP_SLOT/GLOB_DAT destination against the RELRO interval through its last fully protected page. It requires immediate binding, PIE and NX and rejects writable executable loads, TEXTREL and embedded search paths. The extracted check in verify_elf.rs passed four local probes. It rejected the historical Debian debug answer ELF for missing NOW and explicitly reported missing GNU readelf with an empty tool path.
- **D-2.** Run `bash check-c2.sh ROW` from the supplement with an absolute C2 distribution path. It requires the compiler and digest, command statuses, file, ELF, symbol and instruction reports including stderr in the row manifest. All three historical rows passed. Removing the elf.out entry from a temporary manifest caused rejection. New reports remain mandatory.
- **D-3.** proc-control.sh passed in both local profiles. An empty /proc blocks the entry before a CLI import can run. The separate test preloads only the entry bytes and exercises the real imported-file lookup. See the C5 controls below.
- **D-4 · accepted scope limitation.** Concurrent mutation of the source tree is outside the trusted-directory model. Descriptor pinning and frozen file bytes provide no atomic multi-file snapshot. Reassess before expanding the security model. Keep no-follow, identity and containment checks. Do not fall back to unchecked path reads.
- **D-5 · accepted scope limitation.** The linker flags, ELF tests and procfs prerequisite target Linux x86-64 GNU. Revisit linker support, platform hardening equivalents and descriptor handling before adding any OS or linker. No portability waiver.

The local pacman preview selected only extra/qemu-ui-opengl 11.1.4-1 x86_64 (26,076 bytes download, 89,120 installed). All declared dependencies including qemu-common at that version and the pixman ABI are satisfied. No declared conflicts or replacements. This is the smallest indicated addition for the current SDL route. Subsequent inspection confirmed installation and SDL enumeration.

## Replacement candidate gates

The owner authorized the correction commit, freeze and sequential C2–C5 revalidation. Stop on failure and verify each stage before proceeding. The owner subsequently approved offline VM execution. Preserve every historical evidence directory, including the failed header container. Only the two CLI fixes change production behavior. The old candidate cannot qualify the replacement.

1. **Freeze after explicit acceptance and commit authorization.** Review the CLI patch against the supplement, excluding local tools and instructions. Record the new approved commit and tree with `git rev-parse HEAD HEAD^{tree}`. In a fresh evidence root archive exactly that revision with `git archive --format=tar HEAD > "$root/source.tar"` from the repository root. Check the embedded commit with git get-tar-commit-id. Hash the archive, extracted sources, fixtures and revised helpers. Require Cargo.lock SHA-256 `1d9a322f8d1386c0ac289ae9aed97a0efa10e26edd13c79f53ff6525538e2265`. Refresh all source-bearing Rust layers from clean inputs with Rust 1.100.1 and 45 verified archives. Reuse only verified C1 base/native pins and inventories. Preserve the 45 GiB ceiling, sequential offline operation, UID 10001, no host mounts or developer caches. Retain failed attempts separately.
2. **C2.** Use the C2 commands above on Ubuntu 22.04, Ubuntu 24.04 and Debian 12 Slim with empty targets, two jobs and two test threads. Require 135 debug and 135 release per row (810 total), zero skipped or failed. Preserve release binaries, compiler reports including disassembly, tool versions, loader, symbol versions, CPU notes, resources and raw logs. Require D-2 on each row and bind all row manifests in the top manifest. In the Ubuntu 22.04 build retain the matching unit runner from `cargo test --locked --offline -j 2 -p kurumi --bin kurumi --no-run --message-format=json` (unique test-profile compiler-artifact executable) with its digest for D-3 only. Independently review the three rows before pinning the exact Ubuntu 22.04 release compiler. Check hashes before and after each transfer and use. Never strip or relink.
3. **C3.** Repeat the six base/native rows (57 outcomes) and Arch reference checks above. Confirm loader resolution, no Rust/Cargo, frontend operation without cc, missing cc status 2 and successful native build/run with prerequisites.
4. **C4.** Repeat 103 commands per native row (309 total). Compare exact streams, statuses, filesystem effects, diagnostics, GC pressure, OOM and runtime failures against the frozen oracles. Record every difference.
5. **C5.** Rebuild answer, factorial, modules, result, pressure, oom and faulta in both profiles on all three producers. Include explicit RELRO and NOW in the driver trace. Require 42 distinct artifact records, D-1 on every file, and the C5 loader, symbol, ISA, startup, metadata and link-input review above. Reconcile changed notices. Execute each unchanged file on all three clean runtime-only bases (126 exact oracle matches). No compiler, source, test harness or build tools in these targets. Repeat invalid libc on each base (127), noexec temporary storage, missing headers with notmpcopyup and absent linker (2, no published output).
6. **C5 procfs controls.** In separate Ubuntu 22.04 native probes, check a valid entry importing an existing file. Require normal success, then K1107/1 with only the imported file missing. With both files present and /proc masked, assert /proc/self/fd absent and require CLI status 2, empty stdout and a prerequisite diagnostic naming /proc/self/fd. Run the pinned unit runner with `--exact sources::tests::import_after_entry_requires_procfs` normally and masked. Require exactly one pass each, proving a valid import then an I/O error with the prerequisite hint, never a missing-module diagnostic. Preserve mount checks, hashes, streams and statuses separately from CLI results.
7. **Independent VM.** Use only verified replacement paths, manifests and oracles in the approved Ubuntu 22.04.5 procedure above. Verify signed media, TCG qemu64, two vCPUs, 4 GiB RAM, 16 GiB disk within 22 GiB additional space, no host shares or validation network. Execute all 42 payloads before compiler media, then the unchanged CLI and native probes. Preserve guest CPU, kernel, glibc, loader and exact results. Require independent reconciliation and owner acceptance. No universal CPU, kernel or glibc floor follows. PA-001 through PA-006 and KRM-005/006/007 retain their gates. PA-D is unauthorized.

## Replacement C2 verification and C3 reference

Source e2a20acf43f6f3cc9d4981071581b250663342c4, archive SHA-256 `9149b2cbf2d8b0cce070b60956f4d12e4ccbde578f912796002431169f99f5d1`. Preserve both stops. In c2.uPk8KiWo the root-owned 0400 inputs blocked UID 10001 before compilation. v2 used root:10001 with mode 0440 and verified access. In c2-v2/c2.02L8tRAX all 270 Ubuntu 22.04 tests passed before inventory comparison stopped. C1 appended the ld path to dpkg output. v3 checked that path independently in each matching image and required byte equality for the combined inventory. It recovered the stopped row and its binaries without rerunning those tests.

Owner execution, local evidence review. `c2-v3/c2.LoKDiHrJ/SHA256SUMS` SHA-256 `82bf37f7ac65b322132a34c6ad4096796d6f59daa1c72c0702375cc615f9412d`. All three row manifests, frozen source and 45 crate checks per distribution verified. Identical dependency graphs. Each profile had 135 individual passes across 19 harness summaries per distribution, 810 passes with none failed, ignored or filtered. Maximum sampled evidence storage 17,438,707,712 bytes.

| Producer | Release compiler SHA-256 | Row seconds | Sampled peak RSS KiB |
|---|---|---:|---:|
| Ubuntu 22.04 | `1e3124a9a5460e6a66322c9167e887c9e4aa9db9de96bdaf565462f923806225` | 140 | 1557848 |
| Ubuntu 24.04 | `7ccfe094a50bfa311bc868d15482faf3eb9df4695b815484409d41b5cc03aa30` | 144 | 1575116 |
| Debian 12 Slim | `f7270d1c29b01a5200c7608d01b14f4f2848de65b8cc7e3a2520eba232effc99` | 144 | 1521280 |

All three passed the D-1 hardened ELF checks and D-2 report checks. Each x86-64 PIE imports libc.so.6, libgcc_s.so.1 and ld-linux-x86-64.so.2. Highest strong imports GLIBC_2.34 and GCC_4.2.0. Highest weak GLIBC version 2.30 except Ubuntu 24.04 (2.39, pidfd_getpid and pidfd_spawnp). Disassembly includes specialized crc32fast AVX2/AVX512 paths. No ISA floor or minimum supported glibc inferred.

C3 pins the Ubuntu 22.04 binary. Arch reference `c3/arch.NpDRl8hJ` manifest SHA-256 `b9481ca315bab243d85fc39d875ff9454bfa09adef7921f6734f58eb9231795b`. All 11 outcomes matched under env -i, including unformatted check exit 1, direct execution and run. Installed host tools remain visible. Six isolated rows verified below. QEMU now lists SDL with qemu-ui-opengl 11.1.4-1 installed. Offline VM execution was subsequently authorized.

### Replacement C3 clean environments

Owner-run evidence in `c3/c3.oDDgJTfh`, manifest SHA-256 `fd02489a0711dd01afe6fda7a90d0ead47d68f67069405b56a2e602a372686ca`. Verified all six manifests, image IDs, package inventories, transfers, loader output and raw CLI outcomes. The pinned compiler ran on glibc 2.35, 2.39 and 2.36. Each base passed eight checks without Rust, Cargo or cc, including missing cc exit 2 with no output artifact. Each native row passed eleven checks without Rust or Cargo. Direct execution and run both emitted Kurumi followed by LF. All 57 expected statuses matched. The three generated file hashes verified locally within their rows. No cross-target or minimum kernel inference.

Regenerated the 89 C4 fixture files from the frozen archive and verified byte equality of the fixture tar with the historical input.

### Replacement C4 behavior

Owner execution in `c4/c4.un81fbhh`, manifest SHA-256 `abdcc736574af847110a5c75388f8e6afa775f7c9d5589c91a630ce419762ad6`. Verified the manifest hierarchy, three native image identities, compiler transfers, raw outcomes and fixture oracles. Each of Ubuntu 22.04, Ubuntu 24.04 and Debian 12 Slim recorded 64 successes, 11 status 1 diagnostics, six status 2 rejections and 22 status 70 failures. All 309 commands agreed across rows, including 120 debug/release program executions. All 363 raw files per row matched byte for byte without normalization. All 57 before/after pairs per row matched. Elapsed seconds 7/6/6, peak sampled evidence storage 14,348,734,464 bytes. The generated executables are assessed separately in C5.

The replacement C5 helper uses the frozen native test's ELF checker on the host, before runtime transfer. Syntax and manifest checks passed. A historical Ubuntu probe passed and a historical Debian partial RELRO probe failed as expected. These are checker controls only. See the completed container checks below.

### Replacement C5 portability

Niri (@0xniri) ran the isolated matrix on 2026-12-20. Under the replacement root, `c5/c5.T6V5JkXz/SHA256SUMS` has SHA-256 `a161fe0bee27e672350525c718f1101b10eac1f5126da7b828248ddb8cede40f` (966 entries). The separate local recheck in `c5/review/` has manifest digest `8e61839475b5b41187d3ae9bc9d9e9baa09a6f2e266e80b96497098e355b9648`. Elapsed 36 s, peak sampled evidence storage 14,961,799,168 bytes. Both historical stops and the original C5 header failure remain preserved.

Each producer supplied seven programs in both profiles. All 42 hashes matched the corresponding replacement C4 files. Every producer/target pair passed 14/14, including loader resolution, status and byte-exact output. The 126 unique executions include 90 successes and 36 expected status 70 outcomes. Runtime images had no compiler, development headers, source or test runner.

- All 42 ELF64 x86-64 PIEs passed D-1, including Debian. Each has NOW, GNU_RELRO covering the GOT and relocation targets, NX stack, no W+X loads, TEXTREL or embedded search paths. GCC driver previews contain explicit relro and now. Recorded startup and library input hashes match the historical inputs per producer. The 42 build IDs are distinct. No new per-object attribution or legal clearance follows.
- All require libc.so.6 and ld-linux-x86-64.so.2 without dynamic GCC imports. Highest strong GLIBC versions are 2.34 for Ubuntu 22.04 and 2.35 for Ubuntu 24.04 and Debian 12 (the latter two import _dl_find_object). Weak imports reach 2.34. All ran on 2.35. Baseline ISA notes, no observed AVX mnemonics and 30 TZCNT decodes per file motivated the restricted CPU trial documented below.
- Invalid libc yielded 127 on all bases. Ubuntu 22.04 noexec, hidden headers and linker rejection each yielded 2. Normal entry succeeded and genuine missing import gave K1107/1. Masked entry gave the procfs prerequisite diagnostic and 2. Both exact import test runs passed with one test selected each, exercising real module lookup after preloading entry bytes. The CLI cannot reach import lookup when the entry itself fails.

C2–C5 container validation passed for this snapshot. The owner subsequently accepted C5. The [final decision](#final-acceptance) covers the subsequent VM and review.

## Replacement VM review

2026-12-20, owner-operated Ubuntu 22.04.5, kernel 5.15.0-119-generic, restricted qemu64 under TCG. Both validation launches used `-nic none`. The runtime screen shows 42/42. The subsequent CLI screen shows 13/13 using the unchanged C2 Ubuntu 22.04 compiler. Before native provisioning the loader, version, help, check and fmt checks succeeded and missing cc returned 2. Cached guest-only installation with --no-download changed libc6 from 2.35-0ubuntu3.8 to 2.35-0ubuntu3.19. Debug and release builds, both loader checks, both executions and run succeeded after that transition. Do not attribute these native checks to the original libc patch level or infer universal CPU, kernel or libc minima.

Check `review/observations.sha256` (SHA-256 `20820ee070283d3087e44c4aeda5c6b76105e1a8de0686ee776320cbe92dc7e5`), then runtime-tools.sha256 and cli-tools.sha256 from that directory. Compare the two preserved screenshots with the guest manifests. Both QEMU exits were 0 with empty stderr. CLI ended 2026-12-20 09:24:49 UTC. Owner execution and local evidence reconciliation are complete. The [final review](#final-acceptance) followed this local reconciliation.

Verify the VM review manifest SHA256SUMS (259 entries, digest `1d599159689361b5b7257f954fe6ee9f936c9b7067a69a1cec3164d9a6c75592`). Local reconciliation covered 135 manifests and 8,691 entries including nested duplicates. Two initial path resolution errors are retained in audit.log. The historical C5 review and archived PA-B reference passed from their respective roots.

Read-only debugfs extraction from a temporary sparse copy of the stopped guest volume yielded 247 matching log entries. Guest vm-results.sha256 digest `dc7ffcef8a8fcc317736e84475a234ce37832466ee2b1f9c62f448c8a665b4f3` matches the screen. Local comparison confirmed all 42 runtime streams and statuses, the 13 CLI outcomes and both guest native hashes against Jammy C5. Inspect the exported records without rebooting. Keep PA-001–006 and KRM-005/006/007 open pending their separate gates.

## Final acceptance

On 2026-12-20 Niri (@0xniri) reported the independent **READY FOR OWNER ACCEPTANCE** verdict and granted final PA-C acceptance for `e2a20acf43f6f3cc9d4981071581b250663342c4`. The review reported 0 CRITICAL, 0 HIGH, 0 MEDIUM and 2 LOW findings. Counts in the execution sections describe owner runs and local checks. No additional independent test runs are inferred from the verdict.

- LOW-1 addressed in [PROVENANCE](PROVENANCE.md). Initial preparation limits, later execution and temporary package download permission, offline completion and acceptance are recorded separately.
- LOW-2 addressed by the [C5 replay instructions](#replacement-c5-portability). The preserved checker and evidence are unchanged.
- D-4 and D-5 remain **open as conditionally accepted scope limitations**. Concurrent source-tree mutation is excluded from the Alpha security model. Reassess before expanding that model. Reassess Linux linker flags before adding any OS or linker.

PA-C is closed for this snapshot only. No universal CPU, kernel or glibc minimum follows. PA-001–006 and KRM-005/006/007 remain open. Release artifacts require their own verification and approval. Only [PA-D planning](PA-D.md) is authorized.
