//! Private Linux x86-64 ABI. All kr_*_v1 exports are reserved to this runtime.
//! The embedded archive is compiled with panic=abort. No unwinding crosses C.
use crate::heap::{AllocationError, Header, Heap};
use std::{cell::Cell, ffi::c_void, ptr};

const INVALID: i32 = 71;
const EXHAUSTED: i32 = 70;
const MAX_SLOTS: usize = 16384;

pub(crate) struct RuntimeContext {
    poisoned: bool,
    heap: Heap,
    top: *mut Frame,
}

impl Drop for RuntimeContext {
    fn drop(&mut self) {
        // Revoke access before the allocation records are destroyed.
        OWNER.with(|owner| owner.set(ptr::null_mut()));
    }
}

#[repr(C)]
pub(crate) struct Frame {
    previous: *mut Frame,
    count: usize,
    // Followed in the same allocation by count pointer-sized slots.
}

thread_local! {
    // Identity check only. Never dereference a pointer supplied as a context.
    static OWNER: Cell<*mut RuntimeContext> = const { Cell::new(ptr::null_mut()) };
}

fn on_owner(ctx: *mut RuntimeContext, f: impl FnOnce(&mut RuntimeContext) -> i32) -> i32 {
    OWNER.with(|owner| {
        let active = owner.get();
        if active.is_null() || active != ctx {
            return INVALID;
        }
        // SAFETY: only the active thread can reach this live context, between
        // synchronous callbacks. Read no frame memory after detachment.
        if unsafe { (*active).poisoned } {
            return INVALID;
        }
        owner.set(ptr::null_mut());
        // SAFETY: kr_runtime_v1 keeps this stack object alive throughout entry.
        // Runtime operations are synchronous and do not call back into user code.
        let status = unsafe { f(&mut *active) };
        owner.set(active);
        status
    })
}

type Entry = extern "C" fn(*mut RuntimeContext, *mut c_void) -> i32;

#[unsafe(no_mangle)]
extern "C" fn kr_runtime_v1(limit: usize, entry: Option<Entry>) -> i32 {
    let Some(entry) = entry else { return INVALID };
    with_runtime(limit, |ctx| entry(ctx, ptr::null_mut()))
}

fn with_runtime(limit: usize, entry: impl FnOnce(*mut RuntimeContext) -> i32) -> i32 {
    OWNER.with(|owner| {
        if !owner.get().is_null() {
            return INVALID;
        }
        let mut runtime = RuntimeContext {
            poisoned: false,
            heap: Heap::new(limit),
            top: ptr::null_mut(),
        };
        if std::env::var_os("KURUMI_GC_PROFILE").is_some_and(|value| value == "1") {
            runtime.heap.enable_profile();
        }
        let ctx = &raw mut runtime;
        owner.set(ctx);
        let status = entry(ctx);
        runtime.heap.write_profile();
        // Do not walk a missing pop after the native activation has returned.
        if !runtime.poisoned && runtime.top.is_null() {
            status
        } else {
            INVALID
        }
    })
}

// SAFETY: native code supplies disjoint writable storage for the header plus
// count pointers. It must remain pinned and exclusively registered until leave.
// While registered, inspect only through raw reads derived from frame between
// calls. Direct access through the original storage can invalidate later writes.
// Only the runtime may modify the header. No frame may outlive its activation.
#[unsafe(no_mangle)]
unsafe extern "C" fn kr_enter_v1(ctx: *mut RuntimeContext, frame: *mut Frame, count: usize) -> i32 {
    if frame.is_null() || !frame.is_aligned() || count > MAX_SLOTS {
        return INVALID;
    }
    on_owner(ctx, |runtime| {
        let mut current = runtime.top;
        while !current.is_null() {
            if current == frame {
                return INVALID;
            }
            // SAFETY: linked headers are initialized, pinned and runtime-owned.
            current = unsafe { (*current).previous };
        }
        // SAFETY: the caller supplies the above storage. The slot bound keeps
        // the entire frame below isize::MAX. Publish only after initialization.
        unsafe {
            frame.write(Frame {
                previous: runtime.top,
                count,
            });
            frame.add(1).cast::<*mut Header>().write_bytes(0, count);
        }
        runtime.top = frame;
        0
    })
}

#[unsafe(no_mangle)]
extern "C" fn kr_leave_v1(ctx: *mut RuntimeContext, frame: *mut Frame) -> i32 {
    on_owner(ctx, |runtime| {
        let top = runtime.top;
        if top.is_null() || top != frame {
            return INVALID;
        }
        // SAFETY: only the currently registered frame is accessed, before
        // returning ownership to its caller.
        unsafe {
            runtime.top = (*top).previous;
            top.add(1)
                .cast::<*mut Header>()
                .write_bytes(0, (*top).count);
            (*top).previous = ptr::null_mut();
        }
        0
    })
}

// Called once at the origin of a fatal status, before any stack storage expires.
// Keep OWNER occupied until teardown so even a nested runtime cannot enter.
#[unsafe(no_mangle)]
extern "C" fn kr_detach_v1(ctx: *mut RuntimeContext) -> i32 {
    on_owner(ctx, |runtime| {
        runtime.top = ptr::null_mut();
        runtime.poisoned = true;
        0
    })
}

impl RuntimeContext {
    // Called only while on_owner excludes mutator access. The chain is acyclic
    // because enter rejects duplicates and only leave removes a linked frame.
    fn split(&mut self) -> (&mut Heap, impl Iterator<Item = *mut Header> + '_) {
        let mut frame = self.top;
        let mut index = 0;
        let roots = std::iter::from_fn(move || {
            while !frame.is_null() {
                // SAFETY: registered, pinned, initialized storage. Copy slots
                // using the registered pointer, never borrow the backing frame.
                unsafe {
                    if index < (*frame).count {
                        let slot = frame.add(1).cast::<*mut Header>().add(index);
                        index += 1;
                        return Some(slot.read());
                    }
                    frame = (*frame).previous;
                    index = 0;
                }
            }
            None
        });
        (&mut self.heap, roots)
    }
}

fn failure(error: AllocationError) -> i32 {
    match error {
        AllocationError::InvalidLayout => INVALID,
        AllocationError::Exhausted => EXHAUSTED,
    }
}

#[unsafe(no_mangle)]
extern "C" fn kr_collect_v1(ctx: *mut RuntimeContext) -> i32 {
    on_owner(ctx, |rt| {
        let (heap, roots) = rt.split();
        heap.collect(roots).err().map_or(0, failure)
    })
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn kr_alloc_v1(
    ctx: *mut RuntimeContext,
    frame: *mut Frame,
    index: usize,
    bytes: usize,
    align: usize,
) -> i32 {
    allocate(ctx, frame, index, bytes, align, 0)
}

#[unsafe(no_mangle)]
extern "C" fn kr_alloc_refs_v1(
    ctx: *mut RuntimeContext,
    frame: *mut Frame,
    index: usize,
    count: usize,
) -> i32 {
    let Some(bytes) = count.checked_mul(size_of::<*mut Header>()) else {
        return INVALID;
    };
    allocate(ctx, frame, index, bytes, align_of::<*mut Header>(), count)
}

fn allocate(
    ctx: *mut RuntimeContext,
    frame: *mut Frame,
    index: usize,
    bytes: usize,
    align: usize,
    references: usize,
) -> i32 {
    on_owner(ctx, |runtime| {
        let top = runtime.top;
        if top.is_null() || top != frame {
            return INVALID;
        }
        // SAFETY: the initialized top frame remains registered until leave.
        // Keep a raw pointer, not a mutable borrow, while tracing this slot.
        let slot = unsafe {
            if index >= (*top).count {
                return INVALID;
            }
            let slot = top.add(1).cast::<*mut Header>().add(index);
            if !slot.read().is_null() {
                return INVALID;
            }
            slot
        };
        let (heap, roots) = runtime.split();
        match heap.reserve_object(bytes, align, references, roots) {
            Ok(address) => {
                // SAFETY: tracing has finished and cannot move the frame.
                // No callback or safepoint occurs before publication.
                unsafe { slot.write(address.as_ptr()) };
                0
            }
            Err(error) => failure(error),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    struct Storage {
        frame: Frame,
        slots: [*mut Header; 2],
    }

    impl Storage {
        fn dirty() -> Self {
            Self {
                frame: Frame {
                    previous: ptr::dangling_mut(),
                    count: usize::MAX,
                },
                slots: [ptr::dangling_mut(); 2],
            }
        }
    }

    // SAFETY: frame must come from a live, registered two-slot Storage.
    // Read only between ABI calls, when both slots are initialized.
    unsafe fn read_slots(frame: *mut Frame) -> [*mut Header; 2] {
        // SAFETY: repr(C) places the aligned array immediately after Frame.
        // Copy the pointer values without borrowing the backing storage.
        unsafe { frame.add(1).cast::<[*mut Header; 2]>().read() }
    }

    #[test]
    fn nested_frames_restore_and_clear_roots() {
        let status = with_runtime(40, |ctx| {
            // Keep storage local. Capturing its slots by shared reference
            // would alias the ABI writes through the frame pointers.
            let mut outer = Storage::dirty();
            let mut inner = Storage::dirty();
            let a = (&raw mut outer).cast::<Frame>();
            let b = (&raw mut inner).cast::<Frame>();
            // SAFETY: both allocations hold two slots and stay live through their matching leave.
            assert_eq!(unsafe { kr_enter_v1(ctx, a, 2) }, 0);
            // SAFETY: a covers both initialized slots until the successful leave.
            let roots = || unsafe { read_slots(a) };
            assert_eq!(roots(), [ptr::null_mut(); 2]);
            assert_eq!(kr_alloc_v1(ctx, a, 0, 1, 8), 0);
            let saved = roots()[0];
            assert!(!saved.is_null());
            // SAFETY: b points to separate, live two-slot storage.
            assert_eq!(unsafe { kr_enter_v1(ctx, b, 2) }, 0);
            // SAFETY: enter initialized the aligned header at b. Copy its link
            // through b before any further runtime operation.
            let previous = unsafe { (&raw const (*b).previous).read() };
            assert_eq!(previous, a);
            assert_eq!(kr_leave_v1(ctx, a), INVALID);
            // SAFETY: a remains live. Duplicate entry is rejected before writing.
            assert_eq!(unsafe { kr_enter_v1(ctx, a, 2) }, INVALID);
            assert_eq!(kr_alloc_v1(ctx, a, 1, 0, 8), INVALID);
            assert_eq!(kr_alloc_v1(ctx, b, 0, 0, 8), 0);
            assert_eq!(kr_leave_v1(ctx, b), 0);
            assert!(inner.slots[0].is_null());
            assert!(inner.frame.previous.is_null());
            assert_eq!(kr_leave_v1(ctx, b), INVALID);
            assert_eq!(kr_alloc_v1(ctx, a, 0, 1, 8), INVALID);
            assert_eq!(roots()[0], saved);
            // Even after reclaiming the inner frame’s object, 24 + 24 exceeds 40.
            let failure = kr_alloc_v1(ctx, a, 1, 8, 8);
            assert_eq!(failure, EXHAUSTED);
            assert!(roots()[1].is_null());
            assert_eq!(kr_leave_v1(ctx, a), 0);
            assert!(outer.slots[0].is_null());
            failure
        });
        assert_eq!(status, EXHAUSTED);
    }

    #[test]
    fn rejected_leave_is_atomic_and_detach_is_terminal() {
        let status = with_runtime(256, |ctx| {
            let mut a = Storage::dirty();
            let mut b = Storage::dirty();
            let outer = (&raw mut a).cast::<Frame>();
            let inner = (&raw mut b).cast::<Frame>();
            // SAFETY: both two-slot allocations remain stationary until detachment.
            for frame in [outer, inner] {
                assert_eq!(unsafe { kr_enter_v1(ctx, frame, 2) }, 0);
                assert_eq!(kr_alloc_v1(ctx, frame, 0, 1, 8), 0);
            }
            // SAFETY: snapshot initialized fields through registered pointers
            // only between calls. Neither allocation moves during the snapshots.
            let snapshot = || unsafe {
                [outer, inner].map(|f| {
                    (
                        (&raw const (*f).previous).read(),
                        (&raw const (*f).count).read(),
                        read_slots(f),
                    )
                })
            };
            let before = snapshot();
            assert_eq!(kr_leave_v1(ctx, outer), INVALID);
            assert_eq!(snapshot(), before);
            assert_eq!(
                on_owner(ctx, |rt| {
                    assert_eq!(rt.top, inner);
                    0
                }),
                0
            );
            assert_eq!(kr_detach_v1(ctx), 0);
            // Former frames are no longer registered. Reusing the same storage
            // for a fresh entry would succeed if the context were still active.
            assert_eq!(kr_collect_v1(ctx), INVALID);
            assert_eq!(kr_leave_v1(ctx, inner), INVALID);
            assert_eq!(kr_alloc_v1(ctx, inner, 1, 1, 8), INVALID);
            assert_eq!(kr_alloc_refs_v1(ctx, inner, 1, 1), INVALID);
            assert_eq!(kr_detach_v1(ctx), INVALID);
            // SAFETY: live writable storage with space for both slots.
            assert_eq!(unsafe { kr_enter_v1(ctx, inner, 2) }, INVALID);
            assert_eq!(b.slots, before[1].2);
            assert_eq!(with_runtime(0, |_| 0), INVALID);
            0
        });
        assert_eq!(status, INVALID);
        assert_eq!(with_runtime(0, |_| 0), 0);
    }

    #[test]
    fn simulated_oom_keeps_output_null_and_budget_available() {
        let status = with_runtime(24, |ctx| {
            let mut storage = Storage::dirty();
            let frame = (&raw mut storage).cast::<Frame>();
            // SAFETY: storage holds two slots and stays live until leave.
            assert_eq!(unsafe { kr_enter_v1(ctx, frame, 2) }, 0);
            // SAFETY: frame remains registered with two initialized slots until leave.
            let roots = || unsafe { read_slots(frame) };
            on_owner(ctx, |runtime| {
                runtime.heap.fail_next = true;
                0
            });
            assert_eq!(kr_alloc_v1(ctx, frame, 0, 8, 8), EXHAUSTED);
            assert!(roots()[0].is_null());
            assert_eq!(kr_alloc_v1(ctx, frame, 2, 8, 8), INVALID);
            assert_eq!(kr_alloc_v1(ctx, frame, 1, 8, 3), INVALID);
            assert!(roots()[1].is_null());
            assert_eq!(kr_alloc_v1(ctx, frame, 0, 8, 8), 0);
            assert!(!roots()[0].is_null());
            kr_leave_v1(ctx, frame)
        });
        assert_eq!(status, 0);
    }

    #[test]
    fn slot_snapshots_survive_writes_and_cleanup() {
        let status = with_runtime(32, |ctx| {
            let mut storage = Storage::dirty();
            let frame = (&raw mut storage).cast::<Frame>();
            // SAFETY: storage stays aligned and stationary through leave. Only
            // frame is used to access its two initialized slots between calls.
            assert_eq!(unsafe { kr_enter_v1(ctx, frame, 2) }, 0);
            let roots = || unsafe { read_slots(frame) };
            assert_eq!(kr_alloc_v1(ctx, frame, 1, 0, 1), 0);
            let before = roots();
            assert!(before[0].is_null());
            assert!(!before[1].is_null());
            assert_eq!(kr_alloc_v1(ctx, frame, 0, 0, 1), 0);
            let after = roots();
            assert!(!after[0].is_null());
            assert_ne!(after[0], after[1]);
            assert_eq!(after[1], before[1]);
            assert_eq!(kr_leave_v1(ctx, frame), 0);
            assert_eq!(storage.slots, [ptr::null_mut(); 2]);
            0
        });
        assert_eq!(status, 0);
    }

    #[test]
    fn invalid_entry_reentry_and_wrong_thread_are_rejected() {
        assert_eq!(kr_runtime_v1(0, None), INVALID);
        assert_eq!(
            kr_alloc_v1(ptr::null_mut(), ptr::null_mut(), 0, 0, 1),
            INVALID
        );
        let status = with_runtime(0, |ctx| {
            let address = ctx.addr();
            let other =
                std::thread::spawn(move || on_owner(ptr::without_provenance_mut(address), |_| 0));
            assert_eq!(other.join().unwrap(), INVALID);
            assert_eq!(with_runtime(0, |_| 0), INVALID);
            // SAFETY: null and excessive counts are rejected before access.
            assert_eq!(unsafe { kr_enter_v1(ctx, ptr::null_mut(), 1) }, INVALID);
            assert_eq!(
                unsafe { kr_enter_v1(ctx, ptr::dangling_mut(), MAX_SLOTS + 1) },
                INVALID
            );
            assert_eq!(kr_leave_v1(ctx, ptr::null_mut()), INVALID);
            0
        });
        assert_eq!(status, 0);
    }

    #[test]
    fn last_slot_and_invalid_allocation_requests() {
        assert_eq!(size_of::<Frame>(), 16);
        assert_eq!(align_of::<Frame>(), 8);
        assert_eq!(std::mem::offset_of!(Frame, previous), 0);
        assert_eq!(std::mem::offset_of!(Frame, count), 8);
        assert_eq!(
            with_runtime(16, |ctx| {
                let mut words = vec![ptr::null_mut::<Header>(); MAX_SLOTS + 2];
                let frame = words.as_mut_ptr().cast::<Frame>();
                // SAFETY: rejection precedes header access for misaligned addresses.
                let unaligned = frame.cast::<u8>().wrapping_add(1).cast::<Frame>();
                assert_eq!(unsafe { kr_enter_v1(ctx, unaligned, 0) }, INVALID);
                // SAFETY: two aligned header words and MAX_SLOTS initialized slots.
                // No vector access or reallocation until successful removal.
                assert_eq!(unsafe { kr_enter_v1(ctx, frame, MAX_SLOTS) }, 0);
                let last = MAX_SLOTS - 1;
                assert_eq!(kr_alloc_v1(ctx, frame, MAX_SLOTS, 0, 8), INVALID);
                for (size, align) in [(0, 0), (0, 16), (usize::MAX, 1), (isize::MAX as usize, 8)] {
                    assert_eq!(kr_alloc_v1(ctx, frame, last, size, align), INVALID);
                }
                assert_eq!(kr_alloc_v1(ctx, frame, last, 0, 8), 0);
                assert_eq!(kr_collect_v1(ctx), 0);
                assert_eq!(kr_alloc_v1(ctx, frame, 0, 0, 8), EXHAUSTED);
                assert_eq!(kr_leave_v1(ctx, frame), 0);
                assert!(words[MAX_SLOTS + 1].is_null());
                0
            }),
            0
        );
    }

    #[test]
    fn unbalanced_exit_is_fatal_and_does_not_poison_next_run() {
        let mut storage = Storage::dirty();
        let frame = (&raw mut storage).cast::<Frame>();
        // SAFETY: storage survives the entire context even on the unbalanced exit.
        let status = with_runtime(0, |ctx| unsafe { kr_enter_v1(ctx, frame, 2) });
        assert_eq!(status, INVALID);
        assert!(OWNER.with(Cell::get).is_null());
        for _ in 0..128 {
            let status = with_runtime(16, |ctx| {
                // SAFETY: storage is reused only after the previous runtime exited.
                assert_eq!(unsafe { kr_enter_v1(ctx, frame, 2) }, 0);
                assert_eq!(kr_alloc_v1(ctx, frame, 0, 0, 1), 0);
                kr_leave_v1(ctx, frame)
            });
            assert_eq!(status, 0);
        }
    }
}

#[cfg(test)]
#[path = "../../../experiments/e03/graph.rs"]
mod graph;
