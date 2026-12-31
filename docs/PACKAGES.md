# Packages and reproducible builds

Use `kurumi new shop` for a new application, or `kurumi init DIR` in an existing directory. A library created with `kurumi new pricing --lib` contains `package.toml` and `src/pricing/lib.krm`. Its public functions are imported from `pricing.lib`. The [pricing example](../examples/package_app) runs with `kurumi run --offline` from its application directory.

```sh
kurumi new pricing --lib
kurumi new shop
cd shop
kurumi add pricing --path ../pricing --version '^0.1'
kurumi tree
kurumi check
kurumi build --offline --release
kurumi remove pricing
```

Declare a single source for each package. Requirements follow Rust semver syntax, including `^1.2`, `~1.4`, `=1.0.0` and `>=1.0, <2`. Specify prereleases explicitly. Unconstrained path dependencies also accept legacy version labels. Local paths are relative to the manifest that declares them.

## Git and local registry

```sh
# Run inside shop. The repository must contain package.toml at its root.
kurumi add pricing --git ../pricing-repo --rev "$(git -C ../pricing-repo rev-parse HEAD)"
```

Git sources require a full 40-digit commit ID and a local repository path or credential-free HTTPS URL. Kurumi reads blobs from a temporary bare repository. It skips install scripts and rejects symlinks and submodules in the package tree. Verify the commit with the publisher before adding it. A Git dependency may reference an explicit project dependency by name and version.

For local registry testing, pack a library and point a separate application at the same directory.

```sh
(cd pricing && kurumi pack ../registry)
kurumi new consumer
cd consumer
kurumi add pricing --registry ../registry --version '^0.1'
kurumi update
kurumi tree
```

The directory contains `NAME/VERSION.json` (an array of UTF-8 path and source pairs) and `NAME/VERSION.sha256` (lowercase SHA-256 of those bytes). Only `package.toml` and `src/**/*.krm` are accepted. Supply license and attribution files separately when redistributing code. Use a trusted directory. The adjacent checksum detects corruption but cannot authenticate a publisher who controls both files.

Registry libraries declare dependencies as `pricing = { version = "^1" }` under `[dependencies]`. They inherit their registry. The solver tries the highest compatible versions first, backtracks on conflicts and rejects mixed sources for one name. Kurumi never searches a public registry. Native libraries are built separately.

## Lockfiles and cache

Commit `kurumi.toml` and `kurumi.lock`. Review source changes before running `kurumi update`, which refreshes local hashes and resolves available registry versions. To change a Git pin, edit `rev` and run `kurumi update`. Older path-only locks need a one-time update because the digest now includes package metadata. The digest covers the manifest and sorted relative module names and contents, including NUL delimiters.

On a fresh checkout, `kurumi fetch` restores missing Git and registry snapshots using the locked versions and digests. Keep the project-local `.kurumi-cache/` private and out of version control. Builds, tests, checks and runs always resolve offline. Use the same compiler, native libraries and system toolchain for repeatable builds. `kurumiup` manages toolchains independently.
