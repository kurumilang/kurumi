// Build the same heap implementation without exporting benchmark hooks.
#[path = "../../crates/runtime/src/heap.rs"]
mod heap;
use std::time::Instant;
fn main() {
    let mut heap = heap::Heap::new(16 * 1024 * 1024);
    for _ in 0..10 {
        let start = Instant::now();
        let mut live = Vec::with_capacity(10000);
        for i in 0..100000 {
            let p = heap.reserve_object(64, 8, 0, std::iter::empty()).unwrap();
            if i % 10 == 0 {
                live.push(p.as_ptr());
            }
        }
        let allocation = start.elapsed().as_micros();
        let mark = Instant::now();
        heap.collect(live.into_iter()).unwrap();
        let retain = mark.elapsed().as_micros();
        let sweep = Instant::now();
        heap.collect(std::iter::empty()).unwrap();
        println!("{allocation} {retain} {}", sweep.elapsed().as_micros());
    }
}
