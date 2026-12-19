//! Powiązanie procesów potomnych z aplikacją przez Job Object systemu Windows.

use std::io;
use std::mem;
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::ptr;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

/// Uchwyt celowo nie jest zamykany: robi to system, gdy aplikacja się kończy,
/// i właśnie to zamyka procesy potomne.
struct Job(HANDLE);

// SAFETY: uchwyt obiektu jądra jest ważny w całym procesie, niezależnie od wątku.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

/// Sprawia, że system zamknie `child`, gdy ta aplikacja zakończy się w dowolny sposób,
/// także przez awarię lub Menedżer zadań.
pub fn kill_with_this_process(child: &Child) -> io::Result<()> {
    static JOB: OnceLock<Option<Job>> = OnceLock::new();
    let job = JOB
        .get_or_init(|| create_job().ok())
        .as_ref()
        .ok_or_else(|| io::Error::other("nie można utworzyć Job Object"))?;
    // SAFETY: oba uchwyty są otwarte, bo `job` nigdy nie jest zamykany, a `child` żyje.
    match unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn create_job() -> io::Result<Job> {
    // SAFETY: puste wskaźniki oznaczają domyślne zabezpieczenia i brak nazwy.
    let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: wskaźnik i rozmiar opisują tę samą, zainicjowaną strukturę.
    let set = unsafe {
        SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            ptr::from_ref(&limits).cast(),
            mem::size_of_val(&limits) as u32,
        )
    };
    if set == 0 {
        let err = io::Error::last_os_error();
        // SAFETY: uchwyt jest otwarty i nikt inny go nie używa.
        unsafe { CloseHandle(handle) };
        return Err(err);
    }
    Ok(Job(handle))
}
