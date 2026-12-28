//! Gives up every right that reading a document from memory does not need.
//!
//! On Linux and macOS there are no files, no network and no other programs afterwards. On Windows there are no other
//! programs, no windows of others, no writing where the person can write, and an end to the memory; files could still be
//! read there, and the network reached.

#![allow(unsafe_code)] // Only the system can do this, and it is only asked with numbers and structures of its own.

/// To be called before the first byte from a stranger is read. False if the system does not let us: then nothing may be
/// read.
#[cfg(target_os = "linux")]
#[must_use]
pub fn lock_down() -> bool {
    use libc::{
        BPF_ABS, BPF_JEQ, BPF_JMP, BPF_K, BPF_LD, BPF_RET, BPF_W, PR_SET_NO_NEW_PRIVS, RLIMIT_CORE,
        RLIMIT_DATA, RLIMIT_NOFILE, SECCOMP_RET_ALLOW, SECCOMP_RET_ERRNO, SECCOMP_RET_KILL_PROCESS,
        rlimit, sock_filter, sock_fprog,
    };

    /// All that a computation in memory asks for. Everything else fails, also what later systems may add.
    const ALLOWED: &[libc::c_long] = &[
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_readv,
        libc::SYS_writev,
        libc::SYS_close,
        libc::SYS_fstat,
        libc::SYS_lseek,
        libc::SYS_mmap,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_mprotect,
        libc::SYS_madvise,
        libc::SYS_brk,
        libc::SYS_futex,
        libc::SYS_exit,
        libc::SYS_exit_group,
        libc::SYS_clock_gettime,
        libc::SYS_getrandom,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_sigaltstack,
        libc::SYS_sched_yield,
        libc::SYS_sched_getaffinity,
        libc::SYS_getpid,
        libc::SYS_gettid,
    ];
    #[cfg(target_arch = "x86_64")]
    const MACHINE: u32 = 0xC000_003E;
    #[cfg(target_arch = "aarch64")]
    const MACHINE: u32 = 0xC000_00B7;

    let limit = |of, most: libc::rlim_t| {
        let both = rlimit {
            rlim_cur: most,
            rlim_max: most,
        };
        // SAFETY: the structure is whole and lives long enough.
        unsafe { libc::setrlimit(of, &raw const both) == 0 }
    };
    if !(limit(RLIMIT_CORE, 0) && limit(RLIMIT_NOFILE, 0) && limit(RLIMIT_DATA, 1 << 30)) {
        return false;
    }

    let rule = |code: u32, yes, no, value| sock_filter {
        code: code as u16, // They are all small.
        jt: yes,
        jf: no,
        k: value,
    };
    let (load, equal, answer) = (
        BPF_LD | BPF_W | BPF_ABS,
        BPF_JMP | BPF_JEQ | BPF_K,
        BPF_RET | BPF_K,
    );
    // The machine stands at 4 and the number of the call at 0.
    let mut rules = vec![
        rule(load, 0, 0, 4),
        rule(equal, 1, 0, MACHINE),
        rule(answer, 0, 0, SECCOMP_RET_KILL_PROCESS),
        rule(load, 0, 0, 0),
    ];
    for call in ALLOWED {
        rules.push(rule(equal, 0, 1, *call as u32));
        rules.push(rule(answer, 0, 0, SECCOMP_RET_ALLOW));
    }
    rules.push(rule(answer, 0, 0, SECCOMP_RET_ERRNO | 1));
    let program = sock_fprog {
        len: rules.len() as u16,
        filter: rules.as_mut_ptr(),
    };
    // SAFETY: the rules outlive both calls, and their number is right.
    unsafe {
        libc::prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::prctl(
                libc::PR_SET_SECCOMP,
                libc::SECCOMP_MODE_FILTER,
                &raw const program,
            ) == 0
    }
}

#[cfg(target_os = "macos")]
#[must_use]
pub fn lock_down() -> bool {
    use std::ffi::{c_char, c_int};

    unsafe extern "C" {
        // Old, but there is no other way for a part of an application.
        static kSBXProfilePureComputation: c_char;
        fn sandbox_init(profile: *const c_char, flags: u64, trouble: *mut *mut c_char) -> c_int;
    }
    const NAMED: u64 = 1;

    let none = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    let mut trouble = std::ptr::null_mut();
    // SAFETY: both structures live long enough, and the profile is one of the system's own.
    unsafe {
        libc::setrlimit(libc::RLIMIT_CORE, &raw const none) == 0
            && sandbox_init(
                &raw const kSBXProfilePureComputation,
                NAMED,
                &raw mut trouble,
            ) == 0
    }
}

#[cfg(windows)]
#[must_use]
pub fn lock_down() -> bool {
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        SID, SID_AND_ATTRIBUTES, SID_IDENTIFIER_AUTHORITY, SetTokenInformation,
        TOKEN_ADJUST_DEFAULT, TOKEN_MANDATORY_LABEL, TokenIntegrityLevel,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
        JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOB_OBJECT_UILIMIT, JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::SystemServices::SE_GROUP_INTEGRITY;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// Everything that a process could do to the windows of others.
    const ALL: JOB_OBJECT_UILIMIT = 0xFF;

    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_ACTIVE_PROCESS
        | JOB_OBJECT_LIMIT_PROCESS_MEMORY
        | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    limits.BasicLimitInformation.ActiveProcessLimit = 1;
    limits.ProcessMemoryLimit = 1 << 30;
    let windows = JOBOBJECT_BASIC_UI_RESTRICTIONS {
        UIRestrictionsClass: ALL,
    };
    // The lowest trust there is: nothing that belongs to the person can be changed with it.
    let mut untrusted = SID {
        Revision: 1,
        SubAuthorityCount: 1,
        IdentifierAuthority: SID_IDENTIFIER_AUTHORITY {
            Value: [0, 0, 0, 0, 0, 16],
        },
        SubAuthority: [0],
    };
    let label = TOKEN_MANDATORY_LABEL {
        Label: SID_AND_ATTRIBUTES {
            Sid: (&raw mut untrusted).cast(),
            Attributes: SE_GROUP_INTEGRITY as u32,
        },
    };
    // SAFETY: every structure is whole, is as large as is said, and lives longer than the calls.
    unsafe {
        let us = GetCurrentProcess();
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null()
            || SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            || SetInformationJobObject(
                job,
                JobObjectBasicUIRestrictions,
                (&raw const windows).cast(),
                size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
            ) == 0
            || AssignProcessToJobObject(job, us) == 0
        {
            return false;
        }
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(us, TOKEN_ADJUST_DEFAULT, &raw mut token) == 0 {
            return false;
        }
        let size = size_of::<TOKEN_MANDATORY_LABEL>() + size_of::<SID>();
        let done = SetTokenInformation(
            token,
            TokenIntegrityLevel,
            (&raw const label).cast(),
            size as u32,
        ) != 0;
        CloseHandle(token);
        done
    }
}
