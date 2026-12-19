# 006 · Import identity and missing modules

**Approved by Niri (@notniri) for Phase 5.5D.**

An import binds a public declaration directly in the importing file. Reject a
second binding of the same original declaration in that file with K1107,
including under another alias. Other files have independent binding sets.

A missing imported module is an invalid program (K1107 at the import, exit 1).
A missing entry, permission denial or other filesystem read failure remains
an I/O error (exit 2). Never retry with another root or follow a link.
See the [graph contract](../PHASE-5.5.md#55d--modules-and-imports).
