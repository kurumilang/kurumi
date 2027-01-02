//! Collection runs synchronously with exclusive access to the owner's heap.
use super::{AllocationError, Header, Heap};
use std::ptr;

impl Heap {
    // Only the allocation record determines which payload words are edges.
    // Never dereference a root or edge supplied by the mutator.
    fn mark(&mut self, address: *mut Header, work: &mut Vec<usize>) -> Result<(), AllocationError> {
        if address.is_null() {
            return Ok(());
        }
        let index = self
            .objects
            .binary_search_by_key(&address.addr(), |obj| obj.address.addr().get())
            .map_err(|_| AllocationError::InvalidLayout)?;
        if !self.objects[index].marked {
            self.objects[index].marked = true;
            work.push(index);
        }
        Ok(())
    }

    pub(crate) fn collect(
        &mut self,
        roots: impl Iterator<Item = *mut Header>,
    ) -> Result<(), AllocationError> {
        let sample = self
            .profile
            .as_ref()
            .map(|_| (std::time::Instant::now(), self.objects.len(), self.used));
        let mut work = Vec::new();
        #[cfg(test)]
        if std::mem::take(&mut self.fail_mark) {
            return Err(AllocationError::Exhausted);
        }
        // Reserve before changing marks. Each record enters the queue at most once.
        work.try_reserve_exact(self.objects.len())
            .map_err(|_| AllocationError::Exhausted)?;
        self.objects.sort_unstable_by_key(|obj| obj.address.addr());
        let result = self.trace(roots, &mut work);
        if result.is_err() {
            for object in &mut self.objects {
                object.marked = false;
            }
            return result;
        }
        self.objects.retain_mut(|object| {
            if std::mem::take(&mut object.marked) {
                true
            } else {
                // Each record was charged once, at insertion.
                self.used -= object.layout.size();
                false
            }
        });
        if let (Some(p), Some((start, objects, bytes))) = (&mut self.profile, sample) {
            p.collections = p.collections.saturating_add(1);
            p.swept_objects = p.swept_objects.saturating_add(objects - self.objects.len());
            p.swept_bytes = p.swept_bytes.saturating_add(bytes - self.used);
            p.retained_objects = self.objects.len();
            p.retained_bytes = self.used;
            p.collection_ns = p.collection_ns.saturating_add(start.elapsed().as_nanos());
        }
        Ok(())
    }

    fn trace(
        &mut self,
        roots: impl Iterator<Item = *mut Header>,
        work: &mut Vec<usize>,
    ) -> Result<(), AllocationError> {
        for root in roots {
            self.mark(root, work)?;
        }
        while let Some(index) = work.pop() {
            let object = &self.objects[index];
            let count = object.references;
            let address = object.address.as_ptr();
            for i in 0..count {
                // SAFETY: allocation checked count * pointer size, aligned and
                // zeroed every slot. The record owns this block until sweep.
                let edge = unsafe { ptr::read(address.add(1).cast::<*mut Header>().add(i)) };
                self.mark(edge, work)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_chain_on_a_small_stack() {
        // Long enough to overflow a recursive marker on this stack.
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(|| {
                let mut heap = Heap::new(24 * 16384);
                let mut head = ptr::null_mut::<Header>();
                for _ in 0..16384 {
                    let node = heap
                        .reserve_object(8, 8, 1, [head].into_iter())
                        .unwrap()
                        .as_ptr();
                    // SAFETY: a fresh aligned one-element array, with the previous
                    // head protected during allocation. No collection before store.
                    unsafe { node.add(1).cast::<*mut Header>().write(head) };
                    head = node;
                }
                heap.collect([head].into_iter()).unwrap();
                assert_eq!(heap.used, 24 * 16384);
                heap.collect(std::iter::empty()).unwrap();
                assert_eq!(heap.used, 0);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
