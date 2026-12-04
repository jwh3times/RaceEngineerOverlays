//! PROTOTYPE: hold this process and everything it starts (WebView2's browser,
//! GPU and renderer processes) at below-normal priority with a job object.
//! A process in a job with `JOB_OBJECT_LIMIT_PRIORITY_CLASS` cannot raise its
//! own class: the call succeeds and is ignored. The meter reports what each
//! process in the tree actually ran at, so the run shows whether the clamp held.

use std::sync::OnceLock;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_INC_BASE_PRIORITY_NAME,
    SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PRIORITY_CLASS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess,
    HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcessToken,
    REALTIME_PRIORITY_CLASS,
};
use windows::core::PCWSTR;

/// The job handle, as an integer, once `clamp_below_normal` has run.
static JOB: OnceLock<isize> = OnceLock::new();

/// The job this process was put in, if any.
pub fn handle() -> Option<HANDLE> {
    JOB.get().map(|&h| HANDLE(h as *mut _))
}

/// Puts this process in a new job whose processes all run at below normal and
/// die with it. Call before WebView2 starts, so its processes are born inside.
pub fn clamp_below_normal() -> Result<()> {
    // The docs ask for this privilege when setting a priority-class limit. An
    // elevated shell holds it disabled; enabling it is a no-op without it.
    enable_privilege(SE_INC_BASE_PRIORITY_NAME);
    // SAFETY: plain job-object calls on handles we own; `info` outlives the call.
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).context("CreateJobObjectW")?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_PRIORITY_CLASS | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        info.BasicLimitInformation.PriorityClass = BELOW_NORMAL_PRIORITY_CLASS.0;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .context("SetInformationJobObject (priority-class limit)")?;
        AssignProcessToJobObject(job, GetCurrentProcess()).context("AssignProcessToJobObject")?;
        // Kept open for the life of the process: closing it would kill the tree.
        let _ = JOB.set(job.0 as isize);
    }
    Ok(())
}

fn enable_privilege(name: PCWSTR) {
    // SAFETY: token calls on our own process; every out-param is a valid local.
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
        .is_err()
        {
            return;
        }
        let mut luid = LUID::default();
        if LookupPrivilegeValueW(PCWSTR::null(), name, &mut luid).is_ok() {
            let tp = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            let _ = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None);
        }
        let _ = CloseHandle(token);
    }
}

/// Orders priority classes from lowest (0) to highest; unknown values sort last.
pub fn class_rank(class: u32) -> u8 {
    match class {
        c if c == IDLE_PRIORITY_CLASS.0 => 0,
        c if c == BELOW_NORMAL_PRIORITY_CLASS.0 => 1,
        c if c == NORMAL_PRIORITY_CLASS.0 => 2,
        c if c == ABOVE_NORMAL_PRIORITY_CLASS.0 => 3,
        c if c == HIGH_PRIORITY_CLASS.0 => 4,
        c if c == REALTIME_PRIORITY_CLASS.0 => 5,
        _ => 6,
    }
}

pub fn rank_name(rank: u8) -> &'static str {
    [
        "idle",
        "below-normal",
        "normal",
        "above-normal",
        "high",
        "realtime",
        "unknown",
    ][usize::from(rank.min(6))]
}
