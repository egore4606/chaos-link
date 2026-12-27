use std::mem::{size_of, zeroed};
use std::os::windows::io::RawHandle;
use std::ptr;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

/// Owns a Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
///
/// Any child process assigned to this job (specifically `cloudflared.exe`) is guaranteed
/// by the Windows kernel to be terminated immediately if this handle is dropped or if
/// Chaos Link terminates unexpectedly.
pub struct JobObject {
    handle: HANDLE,
}

// SAFETY: A Win32 kernel Job Object `HANDLE` is an opaque kernel handle that can be
// safely transferred between threads and used concurrently by Win32 job APIs; this
// wrapper uniquely owns the handle and closes it once in `Drop`.
unsafe impl Send for JobObject {}
// SAFETY: Win32 kernel Job Object handles are thread-safe for `AssignProcessToJobObject`.
unsafe impl Sync for JobObject {}

impl JobObject {
    pub fn new_kill_on_close() -> Result<Self, String> {
        // SAFETY: Passing null security attributes and null name creates a new unnamed
        // Job Object owned by this process.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            // SAFETY: `GetLastError` reads the calling thread's error slot.
            let err = unsafe { GetLastError() };
            return Err(format!("CreateJobObjectW failed with Win32 error {err}"));
        }

        // SAFETY: `JOBOBJECT_EXTENDED_LIMIT_INFORMATION` is a plain C struct of integers
        // where all-zero is a valid initial representation.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

        // SAFETY: `handle` is a valid Job Object handle, `info` is properly initialized
        // and sized, and `SetInformationJobObject` copies it synchronously.
        let ok = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            // SAFETY: Reading error and closing our newly created handle on failure.
            let err = unsafe {
                let e = GetLastError();
                CloseHandle(handle);
                e
            };
            return Err(format!(
                "SetInformationJobObject failed with Win32 error {err}"
            ));
        }

        Ok(Self { handle })
    }

    pub fn assign_process(&self, process_handle: RawHandle) -> Result<(), String> {
        // SAFETY: `self.handle` is a live Job Object handle owned by `self`, and
        // `process_handle` is a valid Win32 process handle borrowed from a live `Child`.
        let ok = unsafe { AssignProcessToJobObject(self.handle, process_handle as HANDLE) };
        if ok == 0 {
            // SAFETY: `GetLastError` reads the calling thread's error slot.
            let err = unsafe { GetLastError() };
            return Err(format!(
                "AssignProcessToJobObject failed with Win32 error {err}"
            ));
        }
        Ok(())
    }
}

impl Drop for JobObject {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` is uniquely owned by `self` and closed exactly once.
            // Closing it triggers `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` for assigned children.
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    #[test]
    fn dropping_job_object_terminates_child_process() {
        let job = JobObject::new_kill_on_close().unwrap();
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        job.assign_process(child.as_raw_handle()).unwrap();
        drop(job);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut exited = false;
        while Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                exited = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(exited, "child process must exit when JobObject is dropped");
    }
}
