use std::{
    alloc::{Layout, alloc_zeroed, dealloc},
    ptr::NonNull,
};

#[path = "trace.rs"]
mod trace;

enum Descriptor {
    Bytes,
    References,
}

static REFERENCES: Descriptor = Descriptor::References;
static BYTES: Descriptor = Descriptor::Bytes;

#[repr(C, align(8))]
pub(crate) struct Header {
    descriptor: &'static Descriptor,
    bytes: usize,
}

struct Object {
    address: NonNull<Header>,
    layout: Layout,
    references: usize,
    marked: bool,
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: each successful allocation has one owning record. Headers
        // and byte payloads have no destructors. Roots never own storage.
        unsafe { dealloc(self.address.as_ptr().cast(), self.layout) }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AllocationError {
    InvalidLayout,
    Exhausted,
}

#[derive(Default)]
struct Profile {
    allocations: usize,
    allocated_bytes: usize,
    peak_bytes: usize,
    peak_objects: usize,
    collections: usize,
    swept_objects: usize,
    swept_bytes: usize,
    retained_objects: usize,
    retained_bytes: usize,
    collection_ns: u128,
}

const COLLECTION_HEADROOM: usize = 8 * 1024 * 1024;

pub(crate) struct Heap {
    profile: Option<Profile>,
    #[cfg(test)]
    pub(crate) fail_mark: bool,
    #[cfg(test)]
    pub(crate) fail_next: bool,
    objects: Vec<Object>,
    used: usize,
    limit: usize,
    collect_at: usize,
}

impl Heap {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            #[cfg(test)]
            fail_mark: false,
            #[cfg(test)]
            fail_next: false,
            profile: None,
            objects: Vec::new(),
            used: 0,
            limit,
            collect_at: limit.min(COLLECTION_HEADROOM),
        }
    }

    pub(crate) fn enable_profile(&mut self) {
        self.profile = Some(Profile::default());
    }

    pub(crate) fn write_profile(&self) {
        use std::io::Write;
        if let Some(p) = &self.profile {
            let _ = writeln!(
                std::io::stderr().lock(),
                "kurumi_gc allocations={} allocated_bytes={} peak_bytes={} peak_objects={} collections={} swept_objects={} swept_bytes={} retained_objects={} retained_bytes={} exit_objects={} exit_bytes={} record_capacity_bytes={} collection_ns={} limit_bytes={}",
                p.allocations,
                p.allocated_bytes,
                p.peak_bytes,
                p.peak_objects,
                p.collections,
                p.swept_objects,
                p.swept_bytes,
                p.retained_objects,
                p.retained_bytes,
                self.objects.len(),
                self.used,
                self.objects.capacity() * size_of::<Object>(),
                p.collection_ns,
                self.limit,
            );
        }
    }

    #[cfg(test)]
    pub(crate) fn snapshot(&self) -> (usize, Vec<usize>) {
        (
            self.used,
            self.objects
                .iter()
                .map(|o| o.address.addr().get())
                .collect(),
        )
    }

    #[cfg(test)]
    fn allocate(&mut self, bytes: usize, align: usize) -> Result<NonNull<Header>, AllocationError> {
        self.reserve_object(bytes, align, 0, std::iter::empty())
    }

    pub(crate) fn reserve_object(
        &mut self,
        bytes: usize,
        align: usize,
        references: usize,
        roots: impl Iterator<Item = *mut Header>,
    ) -> Result<NonNull<Header>, AllocationError> {
        use AllocationError::{Exhausted, InvalidLayout};
        if align > align_of::<Header>()
            || (references != 0
                && (align != align_of::<*mut Header>()
                    || references.checked_mul(size_of::<*mut Header>()) != Some(bytes)))
        {
            return Err(InvalidLayout);
        }
        let payload = Layout::from_size_align(bytes, align).map_err(|_| InvalidLayout)?;
        let (layout, _) = Layout::new::<Header>()
            .extend(payload)
            .map_err(|_| InvalidLayout)?;
        let layout = layout.pad_to_align();
        if layout.size() > self.collect_at.saturating_sub(self.used) {
            self.collect(roots)?;
            // Retain headroom for small live heaps and grow with the surviving
            // data, without changing the hard allocation limit.
            self.collect_at = self
                .used
                .saturating_add(self.used.max(COLLECTION_HEADROOM))
                .min(self.limit);
        }
        let total = self
            .used
            .checked_add(layout.size())
            .filter(|&n| n <= self.limit)
            .ok_or(Exhausted)?;
        self.objects.try_reserve(1).map_err(|_| Exhausted)?;
        #[cfg(test)]
        if std::mem::take(&mut self.fail_next) {
            return Err(Exhausted);
        }
        // SAFETY: the nonempty layout includes an aligned Header and the
        // padded payload. No pointer escapes before initialization.
        let address = unsafe {
            let ptr = NonNull::new(alloc_zeroed(layout).cast::<Header>()).ok_or(Exhausted)?;
            ptr.write(Header {
                descriptor: if references == 0 { &BYTES } else { &REFERENCES },
                bytes,
            });
            ptr
        };
        self.objects.push(Object {
            address,
            layout,
            references,
            marked: false,
        });
        self.used = total;
        if let Some(p) = &mut self.profile {
            p.allocations = p.allocations.saturating_add(1);
            p.allocated_bytes = p.allocated_bytes.saturating_add(layout.size());
            p.peak_bytes = p.peak_bytes.max(total);
            p.peak_objects = p.peak_objects.max(self.objects.len());
        }
        Ok(address)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_temporary_objects_before_hard_limit() {
        let mut heap = Heap::new(3 * COLLECTION_HEADROOM);
        heap.enable_profile();
        let root = heap.allocate(16, 8).unwrap();
        for _ in 0..16 {
            heap.reserve_object(COLLECTION_HEADROOM / 2, 8, 0, [root.as_ptr()].into_iter())
                .unwrap();
        }
        let p = heap.profile.as_ref().unwrap();
        assert!(p.collections > 0);
        assert_eq!(p.retained_objects, 1);
        assert!(p.peak_bytes < COLLECTION_HEADROOM);
        assert_eq!(
            heap.reserve_object(3 * COLLECTION_HEADROOM, 8, 0, [root.as_ptr()].into_iter()),
            Err(AllocationError::Exhausted)
        );
    }

    #[test]
    fn profile_distinguishes_swept_and_retained_allocations() {
        let mut heap = Heap::new(256);
        heap.enable_profile();
        let root = heap.allocate(8, 8).unwrap();
        heap.allocate(16, 8).unwrap();
        heap.collect([root.as_ptr()].into_iter()).unwrap();
        let p = heap.profile.as_ref().unwrap();
        assert_eq!(p.allocations, 2);
        assert_eq!(p.allocated_bytes, 56);
        assert_eq!(p.peak_objects, 2);
        assert_eq!((p.swept_objects, p.swept_bytes), (1, 32));
        assert_eq!((p.retained_objects, p.retained_bytes), (1, 24));
        assert_eq!(p.collections, 1);
    }

    #[test]
    fn header_and_payload_are_initialized_and_stable() {
        assert_eq!(size_of::<Header>(), 16);
        assert_eq!(align_of::<Header>(), 8);
        assert_eq!(std::mem::offset_of!(Header, descriptor), 0);
        assert_eq!(std::mem::offset_of!(Header, bytes), 8);
        let mut heap = Heap::new(4096);
        let first = heap.allocate(9, 1).unwrap();
        assert_eq!(heap.used, 32);
        for align in [1, 2, 4, 8].into_iter().cycle().take(64) {
            assert!(heap.allocate(1, align).unwrap().as_ptr().is_aligned());
        }
        assert_eq!(heap.used, 32 + 64 * 24);
        assert_eq!(first, heap.objects[0].address);
        // SAFETY: the first record still owns this header and nine payload bytes.
        unsafe {
            assert!(std::ptr::eq(first.as_ref().descriptor, &BYTES));
            assert_eq!(first.as_ref().bytes, 9);
            let payload = first.as_ptr().add(1).cast::<u8>();
            assert_eq!(std::slice::from_raw_parts(payload, 9), &[0; 9]);
        }
    }

    #[test]
    fn invalid_layouts_never_change_accounting() {
        let mut heap = Heap::new(usize::MAX);
        for (bytes, align) in [
            (1, 0),
            (1, 3),
            (1, 16),
            (usize::MAX, 1),
            (isize::MAX as usize, 1),
        ] {
            assert_eq!(
                heap.allocate(bytes, align),
                Err(AllocationError::InvalidLayout)
            );
        }
        assert_eq!(heap.used, 0);
        assert!(heap.objects.is_empty());
    }

    #[test]
    fn limit_charges_headers_and_padding_even_for_empty_payloads() {
        let mut heap = Heap::new(40);
        let a = heap.allocate(0, 8).unwrap().as_ptr();
        assert_eq!(
            heap.reserve_object(9, 8, 0, [a].into_iter()),
            Err(AllocationError::Exhausted)
        );
        assert_eq!(heap.used, 16);
        let b = heap.allocate(8, 8).unwrap().as_ptr();
        assert_eq!(
            heap.reserve_object(0, 1, 0, [a, b].into_iter()),
            Err(AllocationError::Exhausted)
        );
        assert_eq!(heap.used, 40);
        assert_eq!(heap.objects.len(), 2);
    }
}
