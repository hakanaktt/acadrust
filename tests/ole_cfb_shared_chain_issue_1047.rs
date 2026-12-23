// The structured-storage decoder in `compound_file` must not hand out more
// stream data than the blob holds, even when many directory entries point at
// one sector chain. Every blob is built here. A per-thread counting allocator
// measures the peak, and a run past a hard limit is parked and reported as a
// failure instead of taking the machine down.

use acadrust::compound_file::{
    BinaryRecord, CompoundEntry, CompoundFile, CompoundStorage, CompoundStream,
    CompoundStreamContent, StructuredStoragePayload,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Counting;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static LIMIT: Cell<usize> = const { Cell::new(usize::MAX) };
    static CUR: Cell<usize> = const { Cell::new(0) };
    static PEAK: Cell<usize> = const { Cell::new(0) };
    static BLOCK: Cell<usize> = const { Cell::new(0) };
}
static TRIPPED: AtomicBool = AtomicBool::new(false);

fn grow(by: usize, block: usize) {
    #[expect(clippy::let_underscore_must_use, reason = "allocations made while the thread's locals are torn down are not counted")]
    let _: Result<(), std::thread::AccessError> = ON.try_with(|on| {
        if !on.get() {
            return;
        }
        let cur = CUR.with(|c| c.get()).saturating_add(by);
        if cur > LIMIT.with(|l| l.get()) || block > LIMIT.with(|l| l.get()) {
            TRIPPED.store(true, Ordering::SeqCst);
            loop {
                std::thread::sleep(Duration::from_secs(3600));
            }
        }
        CUR.with(|c| c.set(cur));
        PEAK.with(|p| p.set(p.get().max(cur)));
        BLOCK.with(|b| b.set(b.get().max(block)));
    });
}

fn shrink(by: usize) {
    #[expect(clippy::let_underscore_must_use, reason = "allocations made while the thread's locals are torn down are not counted")]
    let _: Result<(), std::thread::AccessError> = ON.try_with(|on| {
        if on.get() {
            CUR.with(|c| c.set(c.get().saturating_sub(by)));
        }
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grow(layout.size(), layout.size());
        // SAFETY: the caller's guarantees for `alloc` are passed on unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        grow(layout.size(), layout.size());
        // SAFETY: the caller's guarantees for `alloc_zeroed` are passed on unchanged.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size > layout.size() {
            grow(new_size - layout.size(), new_size);
        } else {
            shrink(layout.size() - new_size);
        }
        // SAFETY: the caller's guarantees for `realloc` are passed on unchanged.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        shrink(layout.size());
        // SAFETY: the caller's guarantees for `dealloc` are passed on unchanged.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

static SERIAL: Mutex<()> = Mutex::new(());
const HARD_LIMIT: usize = 64 << 20;

/// Run `f` on its own thread with the allocation limit and a wall clock bound.
fn bounded<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    TRIPPED.store(false, Ordering::SeqCst);
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        LIMIT.with(|l| l.set(HARD_LIMIT));
        CUR.with(|c| c.set(0));
        ON.with(|on| on.set(true));
        let out = f();
        ON.with(|on| on.set(false));
        tx.send(out).unwrap();
    });
    let start = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(v) => return Ok(v),
            Err(RecvTimeoutError::Disconnected) => return Err("the reader panicked".into()),
            Err(RecvTimeoutError::Timeout) => {
                if TRIPPED.load(Ordering::SeqCst) {
                    return Err(format!("allocated past {} MiB", HARD_LIMIT >> 20));
                }
                if start.elapsed() > Duration::from_secs(30) {
                    return Err("ran for over 30 s".into());
                }
            }
        }
    }
}

/// Peak live bytes and biggest single block of `f`, measured from now.
fn lap<T>(f: impl FnOnce() -> T) -> (T, usize, usize) {
    let start = CUR.with(|c| c.get());
    PEAK.with(|p| p.set(start));
    BLOCK.with(|b| b.set(0));
    let out = f();
    (out, PEAK.with(|p| p.get()) - start, BLOCK.with(|b| b.get()))
}

fn few_mb(len: usize) -> usize {
    (4 << 20).max(len * 8)
}

// ── Blob builders ───────────────────────────────────────────────────────────

const END: u32 = 0xFFFF_FFFE;
const FREE: u32 = 0xFFFF_FFFF;
const FATS: u32 = 0xFFFF_FFFD;
const MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

fn put32(v: &mut [u8], off: usize, x: u32) {
    v[off..off + 4].copy_from_slice(&x.to_le_bytes());
}

fn header() -> Vec<u8> {
    let mut h = vec![0u8; 512];
    h[..8].copy_from_slice(&MAGIC);
    h[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
    h[26..28].copy_from_slice(&3u16.to_le_bytes());
    h[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    h[30..32].copy_from_slice(&9u16.to_le_bytes());
    h[32..34].copy_from_slice(&6u16.to_le_bytes());
    put32(&mut h, 44, 1); // FAT sectors
    put32(&mut h, 48, 1); // directory start
    put32(&mut h, 56, 4096); // mini cutoff
    put32(&mut h, 60, END); // mini-FAT start
    put32(&mut h, 68, END); // DIFAT start
    for i in 0..109 {
        put32(&mut h, 76 + i * 4, FREE);
    }
    put32(&mut h, 76, 0); // FAT sector 0
    h
}

fn sector_of(entries: &[u32]) -> Vec<u8> {
    let mut s = vec![0u8; 512];
    for i in 0..128 {
        put32(&mut s, i * 4, *entries.get(i).unwrap_or(&FREE));
    }
    s
}

fn dir_entry(name: &str, kind: u8, start: u32, size: u32) -> Vec<u8> {
    let mut e = vec![0u8; 128];
    let units: Vec<u16> = name.encode_utf16().collect();
    for (i, u) in units.iter().enumerate() {
        e[i * 2..i * 2 + 2].copy_from_slice(&u.to_le_bytes());
    }
    e[64..66].copy_from_slice(&(((units.len() + 1) * 2) as u16).to_le_bytes());
    e[66] = kind;
    put32(&mut e, 68, FREE);
    put32(&mut e, 72, FREE);
    put32(&mut e, 76, FREE);
    put32(&mut e, 116, start);
    put32(&mut e, 120, size);
    e
}

fn dir_sector(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut s = Vec::new();
    for e in entries {
        s.extend_from_slice(e);
    }
    s.resize(512, 0);
    s
}

fn assemble(h: Vec<u8>, sectors: &[Vec<u8>]) -> Vec<u8> {
    let mut b = h;
    for s in sectors {
        b.extend_from_slice(s);
    }
    b
}

/// A blob with a flat run of directory entries and the given data sectors.
/// `entries` is the whole directory (entry 0 is the root); `data_sectors` are
/// appended after the directory chain and listed in the FAT as one chain.
fn big_blob(entries: &[Vec<u8>], data_sectors: usize) -> Vec<u8> {
    let dir_sectors = entries.len().div_ceil(4);
    let mut k = 1;
    while k * 128 < k + dir_sectors + data_sectors {
        k += 1;
    }
    let mut fat = vec![FATS; k];
    for j in 0..dir_sectors {
        fat.push(if j + 1 == dir_sectors {
            END
        } else {
            (k + j) as u32 + 1
        });
    }
    let chain_start = fat.len();
    for j in 0..data_sectors {
        fat.push(if j + 1 == data_sectors {
            END
        } else {
            (chain_start + j) as u32 + 1
        });
    }
    let mut h = header();
    put32(&mut h, 44, k as u32);
    put32(&mut h, 48, k as u32);
    for i in 0..k {
        put32(&mut h, 76 + i * 4, i as u32);
    }
    let mut sectors: Vec<Vec<u8>> = fat.chunks(128).map(sector_of).collect();
    for c in entries.chunks(4) {
        sectors.push(dir_sector(c));
    }
    for _ in 0..data_sectors {
        sectors.push(vec![7u8; 512]);
    }
    assemble(h, &sectors)
}

/// Stream bytes held by a storage and everything below it.
fn kept(storage: &CompoundStorage) -> usize {
    storage
        .entries
        .iter()
        .map(|entry| match entry {
            CompoundEntry::Stream(stream) => stream.content.encode().len(),
            CompoundEntry::Storage(child) => kept(child),
        })
        .sum()
}

/// A VBA `dir` stream (an MS-OVBA container of raw chunks) of `chunks` * 4 KiB.
fn vba_dir(chunks: usize) -> Vec<u8> {
    let mut records = vec![0xFFu8, 0x00];
    records.extend_from_slice(&((chunks * 4096 - 6) as u32).to_le_bytes());
    records.resize(chunks * 4096, 7);
    let mut container = vec![1u8];
    for chunk in records.chunks(4096) {
        container.extend_from_slice(&0x3FFFu16.to_le_bytes());
        container.extend_from_slice(chunk);
    }
    container
}

/// `head` followed by `count` stream entries called `name`, chained as left
/// siblings, all pointing at one chain that holds `data`.
fn sharing_blob(mut head: Vec<Vec<u8>>, name: &str, count: usize, data: &[u8]) -> Vec<u8> {
    let first = head.len();
    for i in 0..count {
        let mut e = dir_entry(name, 2, 0, data.len() as u32);
        if i + 1 < count {
            put32(&mut e, 68, (first + i + 1) as u32);
        }
        head.push(e);
    }
    let dir_sectors = head.len().div_ceil(4);
    let data_sectors = data.len().div_ceil(512);
    let mut fat_sectors = 1;
    while fat_sectors * 128 < fat_sectors + dir_sectors + data_sectors {
        fat_sectors += 1;
    }
    let start = fat_sectors + dir_sectors;
    for e in head.iter_mut().skip(first) {
        put32(e, 116, start as u32);
    }
    let mut blob = big_blob(&head, data_sectors);
    let offset = (start + 1) * 512;
    blob[offset..offset + data.len()].copy_from_slice(data);
    blob
}

fn assert_bounded(blob: Vec<u8>) {
    let n = blob.len();
    assert!(n < 1_500_000, "blob is {n} bytes");
    let (out, peak, block) =
        bounded(move || lap(|| StructuredStoragePayload::decode(&blob))).expect("bounded run");
    assert!(peak <= few_mb(n), "peak {peak} bytes");
    assert!(block <= few_mb(n), "block {block} bytes");
    let held = out.compound_file.map_or(0, |cf| kept(&cf.root));
    assert!(
        held <= n,
        "kept {held} bytes of stream data from a {n} byte blob"
    );
}

#[test]
fn entries_sharing_one_chain_do_not_each_keep_a_copy() {
    let mut root = dir_entry("Root Entry", 5, END, 0);
    put32(&mut root, 76, 1);
    assert_bounded(sharing_blob(vec![root], "s", 3000, &vec![7u8; 1 << 20]));
}

#[test]
fn vba_dir_entries_sharing_one_chain_do_not_each_keep_a_copy() {
    let mut root = dir_entry("Root Entry", 5, END, 0);
    put32(&mut root, 76, 1);
    let mut vba = dir_entry("VBA", 1, END, 0);
    put32(&mut vba, 76, 2);
    assert_bounded(sharing_blob(vec![root, vba], "dir", 2000, &vba_dir(16)));
}

/// The cap must not cost a good file anything: the `dir` stream is looked at
/// before the other streams, and that must not count twice.
#[test]
fn a_vba_storage_with_a_large_dir_stream_keeps_every_stream_whole() {
    let stream = |name: &str, bytes: &[u8]| {
        CompoundEntry::Stream(CompoundStream {
            name: name.to_string(),
            class_id: [0; 16],
            state_bits: 0,
            creation_time: 0,
            modified_time: 0,
            content: CompoundStreamContent::Binary(BinaryRecord::split(bytes, 4096)),
        })
    };
    let (dir, other) = (vba_dir(16), vec![9u8; 20_000]);
    let mut file = CompoundFile::default();
    file.root
        .entries
        .push(CompoundEntry::Storage(CompoundStorage {
            name: "VBA".to_string(),
            entries: vec![stream("dir", &dir), stream("project", &other)],
            ..CompoundStorage::root()
        }));
    let decoded = StructuredStoragePayload::decode(&file.encode())
        .compound_file
        .expect("a compound file");
    assert_eq!(kept(&decoded.root), dir.len() + other.len());
}
