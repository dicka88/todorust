//! What the running app uses of the computer.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Requests sent to the server since the app started.
pub static REQUESTS: AtomicU64 = AtomicU64::new(0);
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

/// One look at the process.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    at: Instant,
    /// Processor time since the start.
    cpu: Duration,
    /// Bytes of memory, as Activity Monitor counts them.
    pub memory: u64,
    pub peak_memory: u64,
    pub threads: u32,
    pub disk_read: u64,
    pub disk_written: u64,
}

/// A reading, and the share of one processor core used since the one before.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub reading: Reading,
    pub cpu_percent: f32,
}

/// How many samples are kept.
pub const KEPT: usize = 60;

pub fn uptime() -> Duration {
    STARTED.elapsed()
}

pub fn requests() -> u64 {
    REQUESTS.load(Ordering::Relaxed)
}

/// Adds a sample. Two closer than half a second would only measure noise.
pub fn sample(samples: &mut Vec<Sample>) {
    let _ = *STARTED;
    let Some(reading) = read() else { return };
    let last = samples.last().map(|s| s.reading);
    let passed = last.map(|l| reading.at.duration_since(l.at));
    if passed.is_some_and(|p| p < Duration::from_millis(500)) {
        return;
    }
    let cpu_percent = match (last, passed) {
        (Some(last), Some(passed)) => {
            reading.cpu.saturating_sub(last.cpu).as_secs_f32() / passed.as_secs_f32() * 100.0
        }
        _ => 0.0,
    };
    samples.push(Sample { reading, cpu_percent });
    let extra = samples.len().saturating_sub(KEPT);
    samples.drain(..extra);
}

#[cfg(target_os = "macos")]
fn read() -> Option<Reading> {
    // SAFETY: both calls fill the structure they are given, whose size or version they are told,
    // for this very process.
    let (task, used, times) = unsafe {
        let pid = libc::getpid();
        let mut task: libc::proc_taskinfo = std::mem::zeroed();
        let size = libc::c_int::try_from(size_of::<libc::proc_taskinfo>()).ok()?;
        let got = libc::proc_pidinfo(pid, libc::PROC_PIDTASKINFO, 0, (&raw mut task).cast(), size);
        let mut used: libc::rusage_info_v4 = std::mem::zeroed();
        let failed = libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, (&raw mut used).cast());
        let mut times: libc::rusage = std::mem::zeroed();
        if got != size || failed != 0 || libc::getrusage(libc::RUSAGE_SELF, &raw mut times) != 0 {
            return None;
        }
        (task, used, times)
    };
    let spent = |t: libc::timeval| {
        Duration::from_secs(t.tv_sec.unsigned_abs()) + Duration::from_micros(t.tv_usec.unsigned_abs().into())
    };
    Some(Reading {
        at: Instant::now(),
        cpu: spent(times.ru_utime) + spent(times.ru_stime),
        memory: used.ri_phys_footprint,
        peak_memory: used.ri_lifetime_max_phys_footprint,
        threads: task.pti_threadnum.unsigned_abs(),
        disk_read: used.ri_diskio_bytesread,
        disk_written: used.ri_diskio_byteswritten,
    })
}

#[cfg(not(target_os = "macos"))]
fn read() -> Option<Reading> {
    None
}

/// "104 MB", in the units of Activity Monitor.
pub fn bytes_label(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    match mb {
        _ if mb >= 1024.0 => format!("{:.1} GB", mb / 1024.0),
        _ if mb >= 10.0 => format!("{mb:.0} MB"),
        _ => format!("{mb:.1} MB"),
    }
}

/// "2 h 5 min"
pub fn time_label(time: Duration) -> String {
    let secs = time.as_secs();
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min", secs / 60),
        _ => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn measures_this_process() {
        let mut samples = Vec::new();
        sample(&mut samples);
        let end = Instant::now() + Duration::from_millis(700);
        while Instant::now() < end {
            std::hint::black_box(0u64.wrapping_add(1));
        }
        sample(&mut samples);
        let last = samples[1];
        // One thread was busy all along; others may have been too.
        assert!(last.cpu_percent > 40.0, "{last:?}");
        assert!(last.reading.memory > 1_000_000 && last.reading.memory <= last.reading.peak_memory);
        assert!(last.reading.threads >= 1);
    }

    #[test]
    fn keeps_the_latest_and_reads_well() {
        let reading = read().unwrap();
        let mut samples = vec![Sample { reading: Reading { at: reading.at - Duration::from_secs(9), ..reading }, cpu_percent: 1.0 }; KEPT];
        sample(&mut samples);
        assert_eq!(samples.len(), KEPT);
        assert_eq!(bytes_label(104 * 1_048_576), "104 MB");
        assert_eq!(bytes_label(1536 * 1_048_576), "1.5 GB");
        assert_eq!(time_label(Duration::from_secs(7500)), "2 h 5 min");
    }
}
