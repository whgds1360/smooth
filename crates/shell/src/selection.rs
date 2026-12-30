use std::sync::{Mutex, OnceLock, atomic::{AtomicBool, Ordering}};
unsafe extern "C" { fn selected_icons(boxes: *mut [i32;4], cap: i32) -> i32; }
pub fn read() -> Option<Vec<[i32;4]>> {
    let mut boxes = vec![[0;4];1024];
    let count = unsafe { selected_icons(boxes.as_mut_ptr(), boxes.len() as i32) };
    if count < 0 { return None; }
    boxes.truncate(count as usize);
    Some(boxes)
}
pub fn sample(active: bool) -> Vec<[i32;4]> {
    static CACHE: Mutex<Vec<[i32;4]>> = Mutex::new(Vec::new());
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static START: OnceLock<()> = OnceLock::new();
    ACTIVE.store(active,Ordering::Relaxed);
    if !active { CACHE.lock().unwrap().clear(); return vec![]; }
    START.get_or_init(|| {
        std::thread::spawn(|| loop {
            if ACTIVE.load(Ordering::Relaxed) {
                let icons = read().unwrap_or_default();
                if ACTIVE.load(Ordering::Relaxed) { *CACHE.lock().unwrap() = icons; }
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        });
    });
    CACHE.lock().unwrap().clone()
}
