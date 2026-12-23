//! Looking a name up in a symbol table is done for every entity that is read,
//! drawn or written, so it does not allocate.

use acadrust::tables::{Layer, Table};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// Counts what this thread allocates, so the other tests do not show.
struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // An error means the thread is ending, with nothing left to count.
        let _counted = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        // SAFETY: the caller's guarantees for `alloc` are passed on unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller's guarantees for `dealloc` are passed on unchanged.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations(work: impl FnOnce()) -> usize {
    let before = ALLOCATIONS.with(Cell::get);
    work();
    ALLOCATIONS.with(Cell::get) - before
}

fn layers(names: &[&str]) -> Table<Layer> {
    let mut table = Table::new();
    for name in names {
        table.add(Layer::new(*name)).unwrap();
    }
    table
}

#[test]
fn finding_a_name_does_not_allocate() {
    let mut table = layers(&["Label_Anno_18", "0"]);
    let count = allocations(|| {
        for _ in 0..100 {
            assert!(table.get("label_anno_18").is_some());
            assert!(table.get_mut("LABEL_ANNO_18").is_some());
            assert!(table.contains("Label_Anno_18"));
            assert!(table.get("no such layer").is_none());
        }
    });
    assert_eq!(count, 0, "allocations");
}

/// Names too long for the short path, and names outside ASCII, still compare
/// without regard to case.
#[test]
fn long_and_non_ascii_names_still_ignore_case() {
    let long = "Long_Layer_".repeat(30);
    let mut table = layers(&[&long, "Ölçü", "Yazı"]);
    assert!(table.contains(&long.to_ascii_lowercase()));
    assert!(table.contains("ÖLÇÜ"));
    assert!(table.get("yazı").is_some());
    assert!(table.get("YAZI").is_none());
    assert!(table.remove(&long.to_ascii_uppercase()).is_some());
    assert!(!table.contains(&long));
}
