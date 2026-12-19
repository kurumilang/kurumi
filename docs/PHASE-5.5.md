# Phase 5.5 · Stage contracts

Baseline `23f22af`. Niri (@notniri) accepted A after independent implementation re-review. Niri (@notniri) accepted B against 760e67a after focused independent re-review. C–D still require approval. No new library, public ABI or general generic inference is required.

## 5.5A · Structs and aggregate values

Start with the [syntax delta](SPEC.md#phase-55-syntax), shared declaration namespace and [value rules](TYPE-SYSTEM.md#phase-55-judgments). Resolve field types before bodies. Keep TypeIds compilation-local. A future nominal generic constructor can use the same ordered argument key. Never serialize these IDs as cache or foreign identities. Intern canonical types and compute [split layouts](ABI.md#phase-55-private-aggregates) once per TypeId using a bounded postorder walk. Reject cycles even through future variant payloads. Cache depth as well as widths. Keep only immediate component offsets and child IDs. Skip zero-width subtrees during copying, clearing and root enumeration. Still evaluate all explicit initializers for effects. Never materialize all leaf paths, including for diagnostics or type printing.

Extend MIR with construction, projection, range copies and initialization state. Follow the [root protocol](MEMORY-MODEL.md#phase-55-aggregate-roots) and copy-before-leave ABI on every aggregate exit. Check sizes before allocating tables or emitting code.

**Independent gate.** Hand-check nested offsets and alias-free replacement. Reject cycles and duplicate labels. A 32-level DAG with repeated unit-only children must take work proportional to distinct types and direct fields for layout and zero work per absent word. Test depth 33 rejection. Extend E-03 and internal E-04 with the identity and failure checks below.

## 5.5B · Option and matches

Use the unary Option constructor, type suffix, tagged layout and exhaustive expression and statement matches. Apply the [approved inference rule](adr/004-diverging-matches.md). Verify canonical equality, nested Some(None) versus None, wrong arity, missing context, duplicate and missing arms, discard, shadowing, mixed returning arms and inactive-slot clearing on reassignment.

## 5.5C · Result and propagation

Add the binary Result constructor, Ok/Err matches and explicit success and early-return MIR edges for postfix `?`. Evaluate once. On Ok retain the projected payload. On Err first copy E into private rooted return storage for the enclosing Result. Abandon the enclosing expression, skip later operands and clear earlier sibling temporaries and partial constructions in reverse acquisition order. Keep the error rooted across cleanup. Charge one disjoint, zero-initialized enclosing-result scratch range per activation to the frame budget. Share it among mutually exclusive returns only after evaluating their operands. Before staging Err, zero inactive capacity, set the tag and copy E without a poll. Retain all active words until handoff. Nested calls own separate scratch. Use the same aggregate handoff as an explicit return. Controlled runtime failure takes the nonzero status path, never an Err value.

Test different success types with equal E, mismatched E, chained propagation, suppressed side effects and managed errors in later call arguments. Inject failure during sibling construction. Compare active roots and null inactive ranges after every variant change.

## 5.5D · Modules and imports

The CLI owns filesystem access. The compiler parses immutable snapshots, resolves identifiers, checks cycles with a path trace and checks the frozen graph. Keep registry I/O out. For check, build and run, treat the selected file as the sole entry and require its main. Reject main functions elsewhere. Both fmt modes parse only the selected file.

Resolve `import util.math.add as sum` to public item add in `util/math.krm` beneath the entry directory, binding only sum (otherwise add). Require exact case and identifier components. Reject duplicate imports, collisions, re-exports and wildcards. Parse diamonds once. Assign file IDs in normalized relative path order. Pair each span with its file ID, including related sites. For multi-file native faults embed escaped relative filenames in a deterministic table and report filename plus byte offset without filesystem access. Preserve single-file output.

Open and pin the entry directory once. Reject symlinks in entry and import components including final names. Resolve components through directory handles without following links, require a regular final file and inspect identity on the same handle used for bounded reading. Reject different graph paths sharing a device/inode pair. Keep handles live through discovery to prevent inode reuse. Reject detected changes to identity, size or modification/change times across a read. Freeze bytes once and never reopen for codegen. This provides per-file snapshots without guaranteeing atomicity across files or protection from a hostile filesystem. Follow [graph budgets](SECURITY.md#phase-55-budgets).

Collect signatures before bodies. Items and fields default to private. Check every exported signature and public field through all type arguments and public nested fields, memoized by canonical type. Reject private types there. Private implementation fields may stay hidden. External projection requires a public field of a public type. External construction requires a public type with every field public, including the vacuous empty case.

## Cross-stage acceptance

- **KRM-005.** Compare canonical IDs across annotations, constructors, aliases and module boundaries. Distinct nominal declarations remain distinct. Reject unbound arguments without guessing from sibling expressions.
- **KRM-006 and KRM-007 remain HIGH and open.** At each permitted safepoint compare exact object identities per frame and slot against an independently authored live set and graph, including duplicate references, temporaries, recursion, branch joins and [failure-only roots when applicable](MEMORY-MODEL.md#phase-55-aggregate-roots). Compare survivors separately. A swapped pointer with unchanged counts, a missing nested root and a stale inactive slot must each fail. Inspect optimized stores. Inject failures after every initializer and at frame removal. Verify zero output before calls, complete copy while rooted, rollback of both output ranges before detachment on status 71, no read on failure and one leave per normally exiting registered frame. Follow the [stage regressions](TESTING.md#phase-55-required-regressions) for fatal exceptions. Observe the non-collecting transfer without inserting a poll. Future async and foreign roots require separate evidence.
- Run boundary triples for [resource budgets](SECURITY.md#phase-55-budgets), debug/release parity, malformed-input recovery and formatter round trips. Reserve K1100 for reserved identifiers, K1101 layout cycles, K1102 invalid fields, K1103 constructor arity, K1104 missing context, K1105 invalid arm coverage, K1106 propagation, K1107 invalid imports, K1108 cycles and K1109 visibility. Keep K0199 for frontend limits, K1008 for entry violations and CompileError::Limit (K1110 for ABI word overflow) for native limits. Keep file-qualified byte spans, related sites and deterministic sorting.
- Owner review covers syntax compatibility breaks, match and inference rules, private ABI and failure policy, project-root selection, visibility, format-only parsing and budget accounting. Implementation approval is recorded in PROVENANCE.md.
