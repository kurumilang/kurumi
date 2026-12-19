# 004 · Returning matches and contextual typing

**Approved by Niri (@notniri) for Phase 5.5B.**

An exhaustive match can exit the enclosing function on every path. Inferring a payload from a subsequent pattern would reverse the direction of type inference. Use the [expected type where available](../TYPE-SYSTEM.md#phase-55-judgments) and diagnose missing independent inference with K1104. Do not add a bottom type.

Track continuation separately. A returning path needs no result local, initialized placeholder or join edge. Check later operands statically, omit their effects and release abandoned managed operands after staging the return value. A short-circuit bypass remains a continuing edge.
