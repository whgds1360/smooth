//! A second, tiny process that waits for the first one to end. However that happens, the
//! Windows taskbar comes back.
use smooth_platform::{taskbar, util};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use windows::core::{HSTRING, Owned};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;

/// What a program that has panicked ends with.
pub const PANIC: u32 = 101;

fn startup_flag(startup: bool) -> Option<&'static str> {
    startup.then_some("--startup")
}

#[test]
fn only_sign_in_recovery_restores_the_tray_icon() {
    assert_eq!(startup_flag(true), Some("--startup"));
    assert_eq!(startup_flag(false), None);
}

fn spawn(how: &str, pid: u32, startup: bool) {
    if let Ok(exe) = std::env::current_exe() {
        // Its own process group, so closing a console does not take it along.
        let _ = Command::new(exe).args([how, &pid.to_string()]).args(startup_flag(startup)).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    }
}
pub fn start(startup: bool) {
    spawn("--guard", std::process::id(), startup);
}
/// The guard is started by a process that ends at once. That way it belongs to nobody, and
/// "End process tree" in Task Manager does not reach it.
pub fn detach(pid: u32, startup: bool) {
    spawn("--watch", pid, startup);
}

/// The guard itself.
pub fn watch(pid: u32, startup: bool) {
    let restore = || {
        taskbar::restore();
        smooth_platform::wins::CompactFolders::recover(pid);
    };
    let code = unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            recover_if_idle(&name(), restore);
            return;
        };
        // Holds almost nothing in memory while it waits.
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        let started = util::now();
        WaitForSingleObject(p, INFINITE);
        let mut code = 0;
        let _ = GetExitCodeProcess(p, &mut code);
        let _ = CloseHandle(p);
        (code, util::now() - started)
    };
    // The next copy may be there already. It looks after the taskbar itself.
    if !recover_if_idle(&name(), restore) {
        return;
    }
    let second = Duration::from_secs(1);
    std::thread::sleep(second * 2);
    if running() {
        return;
    }
    taskbar::settle();
    // Come back after a crash, but not in circles, and not when somebody ended it on purpose.
    let (code, lived) = code;
    if (code == PANIC || code >= 0xC000_0000) && lived > 60 {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe).args(startup_flag(startup)).spawn();
        }
        return;
    }
    // Explorer itself may be down, or just starting. Wait until there is a taskbar to give back,
    // unless another copy has taken over.
    for _ in 0..600 {
        if !taskbar::hidden() || running() {
            break;
        }
        std::thread::sleep(second);
        if !recover_if_idle(&name(), restore) {
            break;
        }
        if !taskbar::hidden() {
            std::thread::sleep(second * 2);
            if !running() {
                taskbar::settle();
            }
        }
    }
}

/// Each data folder has its own instance.
fn name() -> HSTRING {
    let id = util::data_dir().to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    HSTRING::from(format!("Local\\SmoothShell-{id:016x}"))
}
fn running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name()).map(|m| CloseHandle(m)).is_ok() }
}

fn claim(id: &HSTRING) -> Option<Owned<HANDLE>> {
    unsafe {
        let handle = Owned::new(CreateMutexW(None, false, id).ok()?);
        (GetLastError() != ERROR_ALREADY_EXISTS).then_some(handle)
    }
}

// Keep the instance slot until restoration finishes. Checking before the
// retry sleep alone lets an old guard expose the new copy's taskbar.
fn recover_if_idle(id: &HSTRING, recover: impl FnOnce()) -> bool {
    let Some(_slot) = claim(id) else { return false };
    recover();
    true
}

#[test]
fn a_new_copy_cannot_start_halfway_through_guard_recovery() {
    let id = HSTRING::from(format!("Local\\SmoothHandoverTest-{}", std::process::id()));
    assert!(recover_if_idle(&id, || {
        let next = unsafe { CreateMutexW(None, false, &id) }.unwrap();
        let busy = unsafe { GetLastError() == ERROR_ALREADY_EXISTS };
        unsafe { CloseHandle(next).unwrap() };
        assert!(busy);
    }));
    let next = unsafe { CreateMutexW(None, false, &id) }.unwrap();
    assert_ne!(unsafe { GetLastError() }, ERROR_ALREADY_EXISTS);
    assert!(!recover_if_idle(&id, || panic!("a new copy has already taken over")));
    unsafe { CloseHandle(next).unwrap() };
}
/// `true` when this is the only instance using this data folder.
pub fn alone() -> bool {
    let Some(slot) = claim(&name()) else { return false };
    // Keep the handle until this process ends.
    std::mem::forget(slot);
    true
}
/// Wait for a process to end, but not for longer than that.
pub fn ended(pid: u32, time: Duration) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true };
        let gone = WaitForSingleObject(p, time.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        gone
    }
}
