# Changelog

## 0.1.0-alpha.2 (proposed, unreleased)

- Require the test application, sole guild, human operator and empty guild command list to match before Discord test registration.
- Carry upstream notices for 16 crates and the embedded runtime in both archive formats.
- Test signed offline manager operations with disposable keys and check the packaged license texts.

The source archive includes installation, compatibility and limitations in `docs/ALPHA-2-CANDIDATE.md`.

## 0.1.0-alpha.1 (tagged)

- Added single-file syntax and type checking with source diagnostics.
- Added native debug and optimized builds for Linux x86-64 GNU and temporary execution through `kurumi run`.
- Added functions, recursion, typed parameters, inferred locals, conditionals, checked integers, booleans and immutable UTF-8 strings on a tracing heap.
- Added in-place formatting and a read-only `fmt --check` mode.

The compiler and private runtime ABI remain experimental. See [installation and limitations](README.md).
