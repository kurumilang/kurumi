# Evaluating a Kurumi coding assistant

Use a fresh session per task. Give the participant only the output of `python3 tools/evaluation/run.py cli` (or another task name), a clean editor, the compiler and the listed pages under https://docs.kurumi.run/. Permit compiler diagnostics. Exclude repository examples, linked solutions, the test driver and previous attempts. Use the same development revision, documentation snapshot and time limit for every participant. Record elapsed author time from prompt delivery until final submission. Only record token counts reported by the provider.

Ask for main.krm and optional sibling modules in a flat source folder. The harness supplies the named packages and builds a fresh offline project. The pricing fixture is a local package. For Discord, use the simulator directly. Do not provide a token. Keep the evaluator separate from the participant.

On Linux with bubblewrap, user namespaces, prlimit and timeout, fetch the locked dependencies and build the tools once.

```sh
cargo fetch --locked
CARGO_BUILD_JOBS=2 cargo build --locked --offline -p kurumi -p kurumi-http-bridge -p kurumi-discord-bridge -p kurumi-sqlite-bridge
python3 tools/evaluation/run.py database --reviewed-source /absolute/submission --author-seconds 320
```

Review submissions first and use a disposable test machine. The runner copies bounded sources, clears credentials, isolates the network and mounts the toolchain read-only. Native submissions share the sandbox with the checks. Do not rely on this harness to contain hostile code or prevent deliberate cheating.

A nonzero exit means a failed check or runner failure. Compare compilation, runtime, evaluation duration and optional author time and tokens separately. The API field checks source markers. Scenario checks exercise malformed options, SQL punctuation, rejected HTTP requests, simulated permission and ownership decisions or package mutation. They cannot prove correct authorization or exclude hardcoded answers. Inspect the code and review simulator actions before accepting a result. Never count harness self-tests as independent model runs.
