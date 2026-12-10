//! The counters line, written to the log about once a minute: frames presented
//! and shown per surface, CPU per thread, and private memory.

use std::time::Duration;

use reo_overlay::frames::SurfaceFrames;

use crate::threads::Thread;

/// One thread's CPU time over the last interval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadCpu {
    pub name: Option<String>,
    pub cpu: Duration,
}

/// Each thread's CPU time at the last interval's end, to take the next
/// interval's from.
#[derive(Debug, Default)]
pub struct Cpu {
    last: Vec<(u32, Duration)>,
}

impl Cpu {
    /// The CPU each of `threads` spent since the last call. A thread started
    /// since then counts from its start; one that ended is gone.
    pub fn interval(&mut self, threads: &[Thread]) -> Vec<ThreadCpu> {
        let used = threads
            .iter()
            .map(|t| {
                let before = self
                    .last
                    .iter()
                    .find(|(id, _)| *id == t.id)
                    .map_or(Duration::ZERO, |(_, cpu)| *cpu);
                ThreadCpu {
                    name: t.name.clone(),
                    cpu: t.cpu.saturating_sub(before),
                }
            })
            .collect();
        self.last.clear();
        self.last.extend(threads.iter().map(|t| (t.id, t.cpu)));
        used
    }
}

/// This process's private memory, in bytes: what it alone holds, committed.
pub fn private_bytes() -> u64 {
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: fills a local structure of the size passed; the `_EX` form
    // starts with the plain one, as the call expects.
    let read = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        )
    };
    if read.is_ok() {
        counters.PrivateUsage as u64
    } else {
        0
    }
}

/// The counters line for an interval of `elapsed`. Named threads are listed
/// busiest first; unnamed ones, started by Windows and the drivers, are
/// summed.
pub fn line(
    elapsed: Duration,
    frames: &[SurfaceFrames],
    cpu: &[ThreadCpu],
    private_bytes: u64,
) -> String {
    let surfaces: Vec<String> = frames
        .iter()
        .map(|f| format!("{} {}/{}", f.monitor, f.presented, f.shown))
        .collect();
    let surfaces = if surfaces.is_empty() {
        "none (no surfaces)".to_owned()
    } else {
        surfaces.join(", ")
    };

    let mut named: Vec<(&str, Duration)> = cpu
        .iter()
        .filter_map(|t| Some((t.name.as_deref()?, t.cpu)))
        .collect();
    named.sort_by_key(|&(_, cpu)| std::cmp::Reverse(cpu));
    let mut threads: Vec<String> = named
        .iter()
        .map(|(name, cpu)| format!("{name} {} ms", cpu.as_millis()))
        .collect();
    let unnamed: Vec<Duration> = cpu
        .iter()
        .filter(|t| t.name.is_none())
        .map(|t| t.cpu)
        .collect();
    if !unnamed.is_empty() {
        threads.push(format!(
            "{} unnamed thread{} {} ms",
            unnamed.len(),
            if unnamed.len() == 1 { "" } else { "s" },
            unnamed.iter().sum::<Duration>().as_millis()
        ));
    }

    format!(
        "counters over {:.1} s: frames presented/shown {surfaces}; CPU {}; private memory {:.1} \
         MiB",
        elapsed.as_secs_f64(),
        threads.join(", "),
        private_bytes as f64 / (1024.0 * 1024.0)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(id: u32, name: Option<&str>, cpu_ms: u64) -> Thread {
        Thread {
            id,
            name: name.map(str::to_owned),
            cpu: Duration::from_millis(cpu_ms),
            base_priority: 6,
        }
    }

    fn used(name: Option<&str>, cpu_ms: u64) -> ThreadCpu {
        ThreadCpu {
            name: name.map(str::to_owned),
            cpu: Duration::from_millis(cpu_ms),
        }
    }

    #[test]
    fn the_first_interval_counts_each_thread_from_its_start() {
        let mut cpu = Cpu::default();
        let threads = [
            thread(1, Some("reo-app"), 40),
            thread(2, Some("reo-render"), 900),
        ];
        assert_eq!(
            cpu.interval(&threads),
            [used(Some("reo-app"), 40), used(Some("reo-render"), 900)]
        );
    }

    #[test]
    fn later_intervals_count_what_each_thread_spent_since_the_last() {
        let mut cpu = Cpu::default();
        cpu.interval(&[
            thread(1, Some("reo-app"), 40),
            thread(2, Some("reo-render"), 900),
        ]);
        let threads = [
            thread(1, Some("reo-app"), 41),
            thread(2, Some("reo-render"), 2_100),
            // Started during the interval.
            thread(3, Some("reo-session-parse"), 15),
        ];
        assert_eq!(
            cpu.interval(&threads),
            [
                used(Some("reo-app"), 1),
                used(Some("reo-render"), 1_200),
                used(Some("reo-session-parse"), 15),
            ]
        );
        // The parser ended; the next interval counts the others from here.
        let threads = [
            thread(1, Some("reo-app"), 41),
            thread(2, Some("reo-render"), 2_200),
        ];
        assert_eq!(
            cpu.interval(&threads),
            [used(Some("reo-app"), 0), used(Some("reo-render"), 100)]
        );
    }

    #[test]
    fn the_line_has_frames_per_surface_cpu_per_thread_and_private_memory() {
        let frames = [
            SurfaceFrames {
                monitor: r"\\?\DISPLAY#AUS27F4#1".to_owned(),
                presented: 3_600,
                shown: 3_598,
            },
            SurfaceFrames {
                monitor: r"\\?\DISPLAY#AUS2723#2".to_owned(),
                presented: 0,
                shown: 0,
            },
        ];
        let cpu = [
            used(Some("reo-app"), 3),
            used(Some("reo-render"), 1_234),
            used(None, 20),
            used(Some("reo-service"), 800),
            used(None, 5),
        ];
        assert_eq!(
            line(Duration::from_millis(60_020), &frames, &cpu, 43_200_000),
            r"counters over 60.0 s: frames presented/shown \\?\DISPLAY#AUS27F4#1 3600/3598, \\?\DISPLAY#AUS2723#2 0/0; CPU reo-render 1234 ms, reo-service 800 ms, reo-app 3 ms, 2 unnamed threads 25 ms; private memory 41.2 MiB"
        );
    }

    #[test]
    fn a_line_with_no_surfaces_and_only_named_threads_says_so() {
        assert_eq!(
            line(
                Duration::from_secs(60),
                &[],
                &[used(Some("reo-service"), 7)],
                1_048_576
            ),
            "counters over 60.0 s: frames presented/shown none (no surfaces); CPU reo-service \
             7 ms; private memory 1.0 MiB"
        );
    }
}
