use std::{
    alloc::{Layout, alloc_zeroed, dealloc},
    ptr::NonNull,
};

struct Descriptor {
    alignment: usize,
}

// Only opaque byte payloads without reference fields are supported.
static BYTES: Descriptor = Descriptor { alignment: 8 };

#[repr(C, align(8))]
pub(crate) struct Header {
    descriptor: &'static Descriptor,
    flags: u64,
}

struct Object {
    address: NonNull<Header>,
    layout: Layout,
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

pub(crate) struct Heap {
    #[cfg(test)]
    pub(crate) fail_next: bool,
    objects: Vec<Object>,
    used: usize,
    limit: usize,
}

impl Heap {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            #[cfg(test)]
            fail_next: false,
            objects: Vec::new(),
            used: 0,
            limit,
        }
    }

    pub(crate) fn allocate(
        &mut self,
        bytes: usize,
        align: usize,
    ) -> Result<NonNull<Header>, AllocationError> {
        use AllocationError::{Exhausted, InvalidLayout};
        if align > BYTES.alignment {
            return Err(InvalidLayout);
        }
        let payload = Layout::from_size_align(bytes, align).map_err(|_| InvalidLayout)?;
        let (layout, _) = Layout::new::<Header>()
            .extend(payload)
            .map_err(|_| InvalidLayout)?;
        let layout = layout.pad_to_align();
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
                descriptor: &BYTES,
                flags: 0,
            });
            ptr
        };
        self.objects.push(Object { address, layout });
        self.used = total;
        Ok(address)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_payload_are_initialized_and_stable() {
        assert_eq!(size_of::<Header>(), 16);
        assert_eq!(align_of::<Header>(), 8);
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
            assert_eq!(first.as_ref().flags, 0);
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
        heap.allocate(0, 8).unwrap();
        assert_eq!(heap.allocate(9, 8), Err(AllocationError::Exhausted));
        assert_eq!(heap.used, 16);
        heap.allocate(8, 8).unwrap();
        assert_eq!(heap.allocate(0, 1), Err(AllocationError::Exhausted));
        assert_eq!(heap.used, 40);
        assert_eq!(heap.objects.len(), 2);
    }
}
