pub struct CountingAlloc;

static RUST_HEAP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

// SAFETY: forwards to the system allocator unchanged, only counting sizes.
unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        // SAFETY: same contract as ours.
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() {
            RUST_HEAP.fetch_add(layout.size(), std::sync::atomic::Ordering::Relaxed);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        // SAFETY: same contract as ours.
        let p = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !p.is_null() {
            RUST_HEAP.fetch_add(layout.size(), std::sync::atomic::Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: same contract as ours.
        unsafe { std::alloc::System.dealloc(ptr, layout) };
        RUST_HEAP.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, new_size: usize) -> *mut u8 {
        // SAFETY: same contract as ours.
        let p = unsafe { std::alloc::System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            RUST_HEAP.fetch_add(new_size, std::sync::atomic::Ordering::Relaxed);
            RUST_HEAP.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
        }
        p
    }
}

#[global_allocator]
pub static ALLOC: CountingAlloc = CountingAlloc;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn malloc_kb() -> (usize, usize) {
    #[allow(dead_code)]
    #[repr(C)]
    struct MallInfo2 {
        arena: usize,
        ordblks: usize,
        smblks: usize,
        hblks: usize,
        hblkhd: usize,
        usmblks: usize,
        fsmblks: usize,
        uordblks: usize,
        fordblks: usize,
        keepcost: usize,
    }
    unsafe extern "C" {
        fn mallinfo2() -> MallInfo2;
    }
    // SAFETY: a plain glibc call (2.33+) returning a struct by value.
    let m = unsafe { mallinfo2() };
    ((m.uordblks + m.hblkhd) / 1024, m.fordblks / 1024)
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn malloc_kb() -> (usize, usize) {
    (0, 0)
}

pub fn start() {
    if let Some(path) = std::env::var_os("FCQ_STATS") {
        std::thread::spawn(move || {
            loop {
                let kb = RUST_HEAP.load(std::sync::atomic::Ordering::Relaxed) / 1024;
                let (used, free) = malloc_kb();
                let frames = crate::qapp::ffi::frames();
                let _ = std::fs::write(&path, format!("rust_heap_kb {kb}\nmalloc_used_kb {used}\nmalloc_free_kb {free}\nframes {frames}\n"));
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
    }
}

pub fn count_frames() {
    if std::env::var_os("FCQ_STATS").is_some() {
        crate::qapp::ffi::count_frames();
    }
}
