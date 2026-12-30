# 003 · Multicore heap architecture (Deferred)

**Status: Deferred (Post-Alpha; gated on experiment `E-06` and explicit owner approval). Do not implement prematurely.**

## Context

Alpha adopts a single-heap-owner runtime ([ADR 002](002-roots.md)) so root tracking, allocation and collection invariants can be verified before adding parallel heap mutation (`KRM-009`). Long-term general-purpose workloads require a realistic migration path toward multicore execution without baking single-process global heap assumptions into the compiler ABI or runtime contracts.

## Migration-path invariants preserved in Alpha

To avoid premature lock-in while keeping Alpha simple:

1. Pass an explicit `RuntimeContext*` pointer to all private runtime calls rather than storing heap or shadow-stack state in process-global statics.
2. Treat managed references as strictly context-bound and non-`Send`.
3. Restrict cross-thread data transfer to owned native buffers or context-bound, generation-checked opaque handles.

## Candidate post-Alpha models

| Option | Model | Primary strengths | Primary costs and risks |
|---|---|---|---|
| A | **Independent per-core heaps** (isolate / actor heaps) | Thread-local GC pauses; no cross-thread write barriers or global stop-the-world rendezvous; directly aligns with Alpha's explicit `RuntimeContext*` design. | Cross-heap message serialization or deep-copy overhead; higher aggregate memory footprint; explicit transfer semantics required for shared or immutable data. |
| B | **Shared multicore heap** (STW rendezvous or concurrent GC) | Zero-copy sharing of immutable or synchronized managed graphs across threads; lower aggregate heap duplication for large shared datasets. | Requires thread registration, safepoint rendezvous protocol, atomic mark/header transitions, read/write barriers, full concurrent memory model specification and substantially higher verification cost. |

## Decision gate

Neither model is selected or authorized for implementation. Before finalizing the post-Alpha runtime architecture (Phase 9), execute [E-06](../FEASIBILITY.md) to evaluate and measure migration, transfer and synchronization costs associated with independent heaps against representative workloads, conduct an independent review of the findings and obtain explicit owner approval.
