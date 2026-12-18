# 002 · Root tracking and Alpha heap ownership

**Status: Approved by Niri (@notniri), conditional on executable verification (`E-02`, `E-03`).**

Native registers, caller result slots, suspended tasks and foreign callbacks can all retain live references.

Start with precise shadow frames, a non-moving mark-and-sweep collector and a **single-heap-owner runtime for Alpha only** (`KRM-009`). Every runtime entry point accepts an explicit `RuntimeContext*` pointer rather than relying on process-global mutable heap state, and managed references remain context-bound and non-`Send`, preserving a migration path toward future multicore execution ([ADR 003](003-multicore-heaps.md)). This trades root traffic, fragmentation and Alpha single-thread heap ownership for explicit transitions that can be verified at every safepoint. Stable addresses alone give no lifetime guarantee.

Cranelift stack maps could reduce explicit stores but require evidence for metadata retention, final PC mapping, frame walking and every optimized call path. They still need off-stack task and foreign roots. Conservative scanning complicates register coverage and can retain unreachable data. A moving collector additionally requires relocation or indirection across native boundaries.

Reconsider after MIR root-liveness checks (`KRM-006`), result-slot lifecycle verification (`KRM-007`) and executable verification ([E-02 and E-03](../FEASIBILITY.md), [testing](../TESTING.md)). Reject the design if optimized calls lose roots, if cancellation loses ownership (`E-05`) or if acceptable pause bounds require a different collector. Return alternatives to the owner before changing direction.

## Phase 5.5A · Aggregate handoff and terminal failure

The owner authorized the [private aggregate protocol](../ABI.md#phase-55-private-aggregates) after independent architecture review. The owner accepted the implementation after independent re-review. Use disjoint ranges for the entire activation. This costs more stack than lifetime-based reuse but permits a single concrete occupancy check before emission. Aggregate copies complete while both frames are rooted because a multiword result cannot depend on a single register surviving removal. A failed leave cannot safely unwind through a suspect chain. Roll back through the independent output address and permanently detach before any registered storage expires. Only the originating activation detaches.
