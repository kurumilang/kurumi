//! E-03: compare production frames and heap membership to an integer graph.
use super::*;
use std::collections::BTreeSet;

fn snapshot(ctx: *mut RuntimeContext) -> (usize, Vec<usize>) {
    let mut result = None;
    assert_eq!(
        on_owner(ctx, |rt| {
            result = Some(rt.heap.snapshot());
            0
        }),
        0
    );
    result.unwrap()
}

// Fixed-point closure over node IDs. Neither heap metadata nor frame contents
// participate in computing the expected set.
fn reachable(nodes: &[usize], edges: &[(usize, usize)], roots: &[usize]) -> BTreeSet<usize> {
    let mut live: BTreeSet<_> = roots.iter().copied().collect();
    loop {
        let n = live.len();
        for &(a, b) in edges {
            if live.contains(&a) {
                live.insert(b);
            }
        }
        if n == live.len() {
            break;
        }
    }
    live.into_iter().map(|i| nodes[i]).collect()
}

#[test]
fn graph_oracle_and_negative_controls() {
    const EDGES: &[(usize, usize)] = &[(0, 1), (1, 2), (2, 1), (2, 3), (4, 4)];
    for (missing_root, wrong_layout) in [(false, false), (true, false), (false, true)] {
        let status = with_runtime(160, |ctx| {
            // Five slots in the outer frame, one temporary in the inner frame.
            let mut storage = [ptr::null_mut::<Header>(); 7];
            let mut nested = [ptr::null_mut::<Header>(); 3];
            let frame = (&raw mut storage).cast::<Frame>();
            let temp = (&raw mut nested).cast::<Frame>();
            // SAFETY: both aligned arrays have two header words plus the
            // indicated slots, stay stationary and are accessed only via the
            // registered pointers until successful removal.
            assert_eq!(unsafe { kr_enter_v1(ctx, frame, 5) }, 0);
            let mut objects = Vec::new();
            let mut ids = Vec::new();
            for i in 0..5 {
                assert_eq!(kr_collect_v1(ctx), 0);
                let (used, actual) = snapshot(ctx);
                assert_eq!(used, i * 32);
                assert_eq!(
                    actual.into_iter().collect::<BTreeSet<_>>(),
                    ids.iter().copied().collect()
                );
                if wrong_layout && i == 1 {
                    // Same bytes and graph, but the tracer sees a leaf instead
                    // of the edge 1 -> 2. No stale payload is read afterwards.
                    assert_eq!(kr_alloc_v1(ctx, frame, i, 16, 8), 0);
                } else {
                    assert_eq!(kr_alloc_refs_v1(ctx, frame, i, 2), 0);
                }
                // SAFETY: i is an initialized root within the five-slot frame.
                let object = unsafe { frame.add(1).cast::<*mut Header>().add(i).read() };
                objects.push(object);
                ids.push(object.addr());
            }
            let mut next = [0; 5];
            for &(a, b) in EDGES {
                assert!(next[a] < 2);
                // SAFETY: every node is still rooted and has two aligned,
                // initialized pointer-sized words (including the false leaf). Only this thread mutates them.
                unsafe {
                    objects[a]
                        .add(1)
                        .cast::<*mut Header>()
                        .add(next[a])
                        .write(objects[b])
                };
                next[a] += 1;
                assert_eq!(kr_collect_v1(ctx), 0);
            }
            // SAFETY: disjoint three-word storage as above.
            assert_eq!(unsafe { kr_enter_v1(ctx, temp, 1) }, 0);
            // SAFETY: transfer the live object before dropping the five roots.
            // The negative control never dereferences a reclaimed object.
            unsafe {
                if !missing_root {
                    temp.add(1).cast::<*mut Header>().write(objects[0]);
                }
                frame.add(1).cast::<*mut Header>().write_bytes(0, 5);
            }
            for _ in 0..2 {
                assert_eq!(kr_collect_v1(ctx), 0);
                let (used, actual) = snapshot(ctx);
                assert_eq!(used, actual.len() * 32);
                assert_eq!(
                    actual.len(),
                    if missing_root {
                        0
                    } else if wrong_layout {
                        2
                    } else {
                        4
                    }
                );
                let matches =
                    actual.into_iter().collect::<BTreeSet<_>>() == reachable(&ids, EDGES, &[0]);
                assert_eq!(matches, !(missing_root || wrong_layout));
            }
            if !missing_root && !wrong_layout {
                // SAFETY: node 2 survived via 0 -> 1 -> 2. Reassign the only
                // root and verify that the cycle survives without its parent.
                unsafe { temp.add(1).cast::<*mut Header>().write(objects[2]) };
                assert_eq!(kr_collect_v1(ctx), 0);
                assert_eq!(
                    snapshot(ctx).1.into_iter().collect::<BTreeSet<_>>(),
                    reachable(&ids, EDGES, &[2])
                );
            }
            assert_eq!(kr_leave_v1(ctx, temp), 0);
            assert_eq!(kr_collect_v1(ctx), 0);
            assert_eq!(snapshot(ctx), (0, vec![]));
            kr_leave_v1(ctx, frame)
        });
        assert_eq!(status, 0);
    }
}

#[test]
fn pressure_and_mark_failure_are_atomic() {
    let status = with_runtime(24, |ctx| {
        let mut storage = [ptr::null_mut::<Header>(); 4];
        let frame = (&raw mut storage).cast::<Frame>();
        // SAFETY: four aligned words remain pinned for header and two slots.
        let slots = unsafe { frame.add(1).cast::<*mut Header>() };
        assert_eq!(unsafe { kr_enter_v1(ctx, frame, 2) }, 0);
        assert_eq!(kr_alloc_refs_v1(ctx, frame, 0, usize::MAX), INVALID);
        assert_eq!(kr_alloc_refs_v1(ctx, frame, 0, 1), 0);
        let before = snapshot(ctx);
        assert_eq!(
            on_owner(ctx, |rt| {
                rt.heap.fail_mark = true;
                0
            }),
            0
        );
        assert_eq!(kr_alloc_v1(ctx, frame, 1, 1, 1), EXHAUSTED);
        assert_eq!(snapshot(ctx), before);
        // SAFETY: both registered slots are initialized. Use an invalid edge
        // only to verify rejection by address lookup, then repair before retry.
        unsafe {
            assert!(slots.add(1).read().is_null());
            let edge = slots.read().add(1).cast::<*mut Header>();
            edge.write(ptr::dangling_mut());
            assert_eq!(kr_collect_v1(ctx), INVALID);
            assert_eq!(snapshot(ctx), before);
            edge.write(ptr::null_mut());
            slots.write(ptr::null_mut());
        }
        assert_eq!(kr_alloc_v1(ctx, frame, 1, 1, 1), 0);
        assert_eq!(snapshot(ctx).0, 24);
        assert_eq!(kr_leave_v1(ctx, frame), 0);
        assert_eq!(kr_collect_v1(ctx), 0);
        assert_eq!(snapshot(ctx).0, 0);
        0
    });
    assert_eq!(status, 0);
}
