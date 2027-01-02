---
name: kurumi
description: Write, check and repair Kurumi .krm programs, imports, native builds and package manifests.
---

Check the installed version with `kurumi version`. Start with `kurumi new app` or use the existing kurumi.toml. Keep imports above declarations. Import individual items, for example `import std.iter.map`. Use `let` for bindings and `var` for reassignment. Shadowing is rejected, including repeated `let _` in one scope.

Use `fn main()` or `async fn main()`. Propagate errors with `?` inside a function returning a compatible Result. Handle that Result explicitly at the entry point. Prefer a typed empty list such as `let names: List<str> = []`. Look up the signature before writing a package call. The bundled API index covers source modules, not every compiler intrinsic.

Run `kurumi check --format=json src/main.krm` from the project. Correct the earliest diagnostic and recheck. Use `kurumi fmt --check src/main.krm` for a read-only formatting check. For trusted projects, run `kurumi test`. The test command executes native programs. Do not execute untrusted examples or install scripts to resolve an import.

For a configured workspace server, start with `workspace`, `modules` and `dependencies`. Use `project_diagnostics` for local imports and `format` for a preview. Use the exact relative paths returned by the server. External packages need a local CLI check. Test discovery grants no execution permission.

Use `type Name = ExistingType` at module scope to name a concrete type or a concrete generic application. Aliases are transparent, so use a struct when you need type safety between otherwise identical representations. Import public aliases normally. Construct structs and enum variants through their original declaration names.
