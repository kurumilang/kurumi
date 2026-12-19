# 005 · Standalone Result propagation

**Approved by Niri (@notniri) for Phase 5.5C.**

A fallible operation returning Result<unit, E> needs no binding to continue on success. Allow a statement whose outermost operation is postfix `?` with unit success. This keeps value discarding explicit without introducing general expression statements. Grouping the operand is allowed. Grouping the entire propagation does not end the statement in `?`.

Use the ordinary [propagation rules](../TYPE-SYSTEM.md#phase-55-judgments), including exact error identity. The Ok path continues. The Err path uses the [private result range](../ABI.md#phase-55-private-aggregates) before releasing siblings. Propagation alone cannot prove definite return.
