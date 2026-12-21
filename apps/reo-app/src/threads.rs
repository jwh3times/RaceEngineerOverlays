//! reo's threads: their priority, and what each has cost in CPU.

use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HLOCAL, LocalFree};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, GetCurrentProcessId, GetCurrentThread,
    GetThreadDescription, GetThreadTimes, OpenThread, SetPriorityClass, SetThreadDescription,
    THREAD_QUERY_LIMITED_INFORMATION,
};
use windows::core::HSTRING;

/// One of this process's threads, as sampled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    pub id: u32,
    /// Its description, as `std::thread::Builder::name` sets it.
    pub name: Option<String>,
    /// CPU time spent in user and kernel mode since it started.
    pub cpu: Duration,
    /// Its base priority level: 8 is normal.
    pub base_priority: i32,
}

/// Lowers the whole process below normal priority, so every thread reo
/// starts, the main thread included, runs below normal and never takes time
/// from the sim. No thread raises itself.
pub fn lower_priority() -> windows::core::Result<()> {
    // SAFETY: changes this process's own priority class.
    unsafe { SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS) }
}

/// Names the calling thread, as `std::thread::Builder::name` does for the
/// threads it starts.
pub fn name_this_thread(name: &str) {
    // SAFETY: sets the calling thread's own description from a live string.
    let _ = unsafe { SetThreadDescription(GetCurrentThread(), &HSTRING::from(name)) };
}

/// Replaces `into` with this process's threads as they are now. A thread that
/// ends while it is being read is left out.
pub fn sample(into: &mut Vec<Thread>) -> std::io::Result<()> {
    into.clear();
    // SAFETY: a snapshot of the system's threads, closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }?;
    let snapshot = Owned(snapshot);
    // SAFETY: reads this process's id.
    let me = unsafe { GetCurrentProcessId() };
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    // SAFETY: walks the open snapshot into a local entry whose size is set.
    let mut more = unsafe { Thread32First(snapshot.0, &mut entry) }.is_ok();
    while more {
        if entry.th32OwnerProcessID == me
            && let Some(cpu) = cpu(entry.th32ThreadID)
        {
            into.push(Thread {
                id: entry.th32ThreadID,
                name: name(entry.th32ThreadID),
                cpu,
                base_priority: entry.tpBasePri,
            });
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot.0, &mut entry) }.is_ok();
    }
    Ok(())
}

/// A handle closed when it goes.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by this module and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Opens thread `id` to read about it.
fn open(id: u32) -> Option<Owned> {
    // SAFETY: opens a thread of this process for limited queries.
    unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, id) }
        .ok()
        .map(Owned)
}

/// The CPU time thread `id` has spent, in user and kernel mode.
fn cpu(id: u32) -> Option<Duration> {
    let thread = open(id)?;
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: reads the open thread's times into locals.
    unsafe { GetThreadTimes(thread.0, &mut created, &mut exited, &mut kernel, &mut user) }.ok()?;
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    // FILETIME counts 100 ns ticks.
    Some(Duration::from_nanos((ticks(kernel) + ticks(user)) * 100))
}

/// Thread `id`'s description, if it has one.
fn name(id: u32) -> Option<String> {
    let thread = open(id)?;
    // SAFETY: the description is allocated for the caller, read, then freed
    // with `LocalFree` as `GetThreadDescription` requires.
    unsafe {
        let text = GetThreadDescription(thread.0).ok()?;
        let name = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        name.filter(|n| !n.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Normal priority's base level. reo's threads all sit below it.
    const NORMAL_PRIORITY: i32 = 8;
    use std::sync::mpsc;

    #[test]
    fn after_lowering_every_thread_runs_below_normal_including_new_ones() {
        lower_priority().unwrap();
        let (done, wait) = mpsc::channel::<()>();
        let (ready, started) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("reo-test-worker".into())
            .spawn(move || {
                ready.send(()).unwrap();
                let _ = wait.recv();
            })
            .unwrap();
        // spawn can return before the worker has set its Windows thread description.
        started.recv().unwrap();

        let mut threads = Vec::new();
        sample(&mut threads).unwrap();
        assert!(
            threads
                .iter()
                .any(|t| t.name.as_deref() == Some("reo-test-worker"))
        );
        for t in &threads {
            assert!(
                t.base_priority < NORMAL_PRIORITY,
                "{:?} runs at {}",
                t.name,
                t.base_priority
            );
        }
        done.send(()).unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn a_thread_is_found_by_its_name_with_the_cpu_it_spent() {
        let (done, wait) = mpsc::channel::<()>();
        let (spun, spinning) = mpsc::channel::<()>();
        let worker = std::thread::Builder::new()
            .name("reo-test-spinner".into())
            .spawn(move || {
                // A fixed amount of work, not of time: a thread starved on a
                // busy machine takes longer but spends the same CPU.
                let mut x = 0_u64;
                for _ in 0..50_000_000 {
                    x = std::hint::black_box(x.wrapping_add(1));
                }
                spun.send(()).unwrap();
                let _ = wait.recv();
            })
            .unwrap();
        spinning.recv().unwrap();

        let mut threads = Vec::new();
        sample(&mut threads).unwrap();
        let spinner = threads
            .iter()
            .find(|t| t.name.as_deref() == Some("reo-test-spinner"))
            .expect("the spinner is listed");
        // At least one of Windows' 15.6 ms accounting ticks, however busy the
        // machine is while it spins.
        assert!(
            spinner.cpu >= Duration::from_millis(15),
            "{:?}",
            spinner.cpu
        );
        assert!(threads.iter().all(|t| t.id != 0), "every thread has its id");
        done.send(()).unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn a_named_thread_carries_its_name() {
        let name = std::thread::spawn(|| {
            name_this_thread("reo-test-named");
            let mut threads = Vec::new();
            sample(&mut threads).unwrap();
            // SAFETY: reads the calling thread's id.
            let me = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
            threads
                .into_iter()
                .find(|t| t.id == me)
                .and_then(|t| t.name)
        })
        .join()
        .unwrap();
        assert_eq!(name.as_deref(), Some("reo-test-named"));
    }
}
