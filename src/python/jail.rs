//! The walls around the Python of a chat. Inside there are the Python itself, read only, and the
//! working directory of the chat; there is no network and no other file of the user. Linux uses
//! bubblewrap, macOS its own sandbox, and Windows an app container with a job around it. Where the
//! walls cannot be had, nothing runs.

#[cfg(unix)]
use crate::util::Real;
use std::io::{Read, Write};
use std::path::Path;

type Pipes = (Run, Box<dyn Write + Send>, Box<dyn Read + Send>);

// The settings of the process inside, beside those of the sandbox.
fn settings(fonts: &Path, room: &str) -> Vec<(&'static str, String)> {
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8).to_string();
    vec![
        ("MPLBACKEND", String::from("Agg")),
        ("MPLCONFIGDIR", format!("{room}{}natter-mpl", std::path::MAIN_SEPARATOR)),
        ("NATTER_FONTS", fonts.display().to_string()),
        ("NATTER_MEMORY", memory().to_string()),
        ("OPENBLAS_NUM_THREADS", cores.clone()),
        ("OMP_NUM_THREADS", cores),
        ("PYTHONDONTWRITEBYTECODE", String::from("1")),
        ("PYTHONUTF8", String::from("1")),
    ]
}

// The memory it may use: half of what the computer has, between 2 and 16 GB.
fn memory() -> u64 {
    const GB: u64 = 1 << 30;
    (memory_of_computer().unwrap_or(8 * GB) / 2).clamp(2 * GB, 16 * GB)
}

#[cfg(target_os = "linux")]
fn memory_of_computer() -> Option<u64> {
    let about = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = about.lines().find_map(|line| line.strip_prefix("MemTotal:"))?;
    Some(line.split_whitespace().next()?.parse::<u64>().ok()? * 1024)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn memory_of_computer() -> Option<u64> {
    // SAFETY: these ask for two numbers and touch nothing.
    let (pages, size) = unsafe { (libc::sysconf(libc::_SC_PHYS_PAGES), libc::sysconf(libc::_SC_PAGESIZE)) };
    (pages > 0 && size > 0).then(|| pages as u64 * size as u64)
}

#[cfg(windows)]
fn memory_of_computer() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: a structure of numbers whose size is told, filled by the call.
    unsafe {
        let mut held: MEMORYSTATUSEX = std::mem::zeroed();
        held.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut held) != 0).then_some(held.ullTotalPhys)
    }
}

#[cfg(unix)]
pub use unix::*;

#[cfg(unix)]
mod unix {
    use super::*;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};

    pub struct Run {
        child: Mutex<Child>,
        // What the sandbox itself had to say.
        said: Arc<Mutex<Vec<u8>>>,
    }

    impl Run {
        pub fn ended(&self) -> bool {
            self.child.lock().map_or(true, |mut child| !matches!(child.try_wait(), Ok(None)))
        }
        #[cfg(test)]
        pub fn id(&self) -> u32 {
            self.child.lock().map_or(0, |child| child.id())
        }
        pub fn fault(&self) -> String {
            // The last words come a moment after the end.
            std::thread::sleep(std::time::Duration::from_millis(50));
            self.said.lock().map(|said| String::from_utf8_lossy(&said).trim().chars().take(600).collect()).unwrap_or_default()
        }
    }

    impl Drop for Run {
        fn drop(&mut self) {
            if let Ok(child) = self.child.get_mut() {
                crate::util::stop_group(child.id());
                let _ = child.wait();
            }
        }
    }

    #[cfg(test)]
    pub fn is_there(id: u32) -> bool {
        // SAFETY: no signal is sent, the process is only asked for.
        unsafe { libc::kill(id as libc::pid_t, 0) == 0 }
    }

    /// Why there are no walls on this computer, if there are none.
    pub fn missing() -> Option<String> {
        #[cfg(target_os = "macos")]
        {
            (!Path::new(SANDBOX).is_file()).then(|| String::from("the sandbox of macOS (sandbox-exec) was not found"))
        }
        #[cfg(not(target_os = "macos"))]
        {
            crate::tools::jail_check().err()
        }
    }

    pub fn start(python: &Path, runner: &Path, fonts: &Path, place: &Path) -> Result<Pipes, String> {
        let _ = std::fs::create_dir_all(place);
        let place = place.real().map_err(|fault| format!("The working directory cannot be opened: {fault}"))?;
        let mut command = walls(python, runner, fonts, &place)?;
        command.arg("-I").arg(runner).current_dir(&place).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn().map_err(|fault| format!("Python could not be started: {fault}"))?;
        let (Some(input), Some(output), Some(mut faults)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            return Err(String::from("Python has no pipes"));
        };
        let said = Arc::new(Mutex::new(Vec::new()));
        let kept = said.clone();
        std::thread::spawn(move || {
            let mut some = [0u8; 4096];
            while let Ok(read @ 1..) = faults.read(&mut some) {
                if let Ok(mut kept) = kept.lock() {
                    if kept.len() < 8192 {
                        kept.extend_from_slice(&some[..read]);
                    }
                }
            }
        });
        Ok((Run { child: Mutex::new(child), said }, Box::new(input), Box::new(output)))
    }

    #[cfg(not(target_os = "macos"))]
    fn walls(python: &Path, runner: &Path, fonts: &Path, place: &Path) -> Result<Command, String> {
        crate::tools::jail_check()?;
        let bwrap = crate::tools::bwrap_path().ok_or("bubblewrap (bwrap) was not found")?;
        let mut args = crate::tools::jail_args(place, crate::tools::Access::default());
        // The folder with the Python, the runner and the fonts.
        let root = runner.parent().ok_or("Python has no folder")?.display().to_string();
        args.extend([String::from("--ro-bind"), root.clone(), root]);
        for (name, value) in settings(fonts, "/tmp") {
            args.extend([String::from("--setenv"), name.into(), value]);
        }
        let mut command = Command::new(bwrap);
        command.args(args).arg("--").arg(python);
        Ok(command)
    }

    #[cfg(target_os = "macos")]
    const SANDBOX: &str = "/usr/bin/sandbox-exec";

    #[cfg(target_os = "macos")]
    fn walls(python: &Path, runner: &Path, fonts: &Path, place: &Path) -> Result<Command, String> {
        let root = runner.parent().and_then(|root| root.real().ok()).ok_or("Python has no folder")?;
        let room = place.join(crate::tools::TMP_ROOM);
        std::fs::create_dir_all(&room).map_err(|fault| fault.to_string())?;
        let mut command = Command::new(SANDBOX);
        command
            .arg("-D").arg(format!("PYTHON={}", root.display()))
            .arg("-D").arg(format!("PLACE={}", place.display()))
            .arg("-p").arg(PROFILE)
            .arg(python)
            .env_clear()
            .env("HOME", place)
            .env("TMPDIR", &room)
            .env("LANG", "en_US.UTF-8")
            .env("PATH", "/usr/bin:/bin");
        for (name, value) in settings(fonts, &room.display().to_string()) {
            command.env(name, value);
        }
        Ok(command)
    }

    // Everything is closed but what is named here. The last rule that fits a file counts.
    #[cfg(target_os = "macos")]
    const PROFILE: &str = r#"(version 1)
(deny default)
(import "system.sb")
(deny network*)
(allow process-fork)
(allow process-exec (subpath (param "PYTHON")) (subpath "/bin") (subpath "/usr/bin"))
(allow signal (target same-sandbox))
(allow sysctl-read)
(allow file-read-metadata)
(allow file-read* (literal "/") (subpath "/System") (subpath "/usr") (subpath "/bin") (subpath "/Library/Fonts")
  (subpath "/private/var/db/timezone") (subpath (param "PYTHON")) (subpath (param "PLACE")))
(allow file-read* file-write* (subpath (param "PLACE")) (literal "/dev/null"))
(allow file-read* (literal "/dev/random") (literal "/dev/urandom") (literal "/dev/zero"))
"#;
}

#[cfg(windows)]
pub use windows::*;

// An app container sees no file, no device and no network but what is given to its own name. The
// folder of the Python is given to it for reading, and the working directory for reading and writing:
// both by an entry in their access list that means nothing to any other program. The job ends all of
// it with the program, and keeps its memory within bounds.
#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::{null, null_mut};
    use windows_sys::core::PWSTR;
    use windows_sys::Win32::Foundation::{LocalFree, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, WAIT_TIMEOUT};
    use windows_sys::Win32::Security::Authorization::{
        GetNamedSecurityInfoW, SetEntriesInAclW, SetNamedSecurityInfoW, EXPLICIT_ACCESS_W, GRANT_ACCESS, NO_MULTIPLE_TRUSTEE,
        SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
    };
    use windows_sys::Win32::Security::Isolation::{CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName};
    use windows_sys::Win32::Security::{
        AclSizeInformation, EqualSid, FreeSid, GetAce, GetAclInformation, ACCESS_ALLOWED_ACE, ACL, ACL_SIZE_INFORMATION,
        DACL_SECURITY_INFORMATION, PSID, SECURITY_CAPABILITIES, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
    };
    use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_MEMORY,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList, ResumeThread, TerminateProcess,
        UpdateProcThreadAttribute, WaitForSingleObject, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
        EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
        PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    };

    const NAME: &str = "AutumnNatter.Python";

    pub struct Run {
        process: OwnedHandle,
        #[cfg_attr(not(test), allow(dead_code))]
        id: u32,
        // The last handle of the job: with it everything inside ends.
        _job: OwnedHandle,
    }

    impl Run {
        pub fn ended(&self) -> bool {
            // SAFETY: the handle is open for as long as this lives.
            unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) != WAIT_TIMEOUT }
        }
        #[cfg(test)]
        pub fn id(&self) -> u32 {
            self.id
        }
        pub fn fault(&self) -> String {
            if self.ended() { String::from("It ended at once.") } else { String::from("It gave no answer.") }
        }
    }

    #[cfg(test)]
    pub fn is_there(id: u32) -> bool {
        let made = std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {id}"), "/NH"]).output();
        made.is_ok_and(|made| String::from_utf8_lossy(&made.stdout).contains(&id.to_string()))
    }

    pub fn missing() -> Option<String> {
        None
    }

    fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain(Some(0)).collect()
    }

    fn fault(what: &str) -> String {
        format!("{what}: {}", std::io::Error::last_os_error())
    }

    // The name of the container as Windows knows it.
    struct Sid(PSID);
    impl Drop for Sid {
        fn drop(&mut self) {
            // SAFETY: Windows made it, and nothing else holds it.
            unsafe { FreeSid(self.0) };
        }
    }

    fn container() -> Result<Sid, String> {
        let (name, mut sid) = (wide(NAME), null_mut());
        // SAFETY: the texts end with a zero, and `sid` is filled by the call that succeeds.
        unsafe {
            if CreateAppContainerProfile(name.as_ptr(), name.as_ptr(), name.as_ptr(), null(), 0, &mut sid) >= 0 {
                return Ok(Sid(sid));
            }
            // It is there from an earlier run.
            if DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) >= 0 {
                return Ok(Sid(sid));
            }
        }
        Err(fault("Windows made no app container"))
    }

    // Let the container into a folder and all that is in it, unless it is let in already.
    fn let_in(sid: &Sid, folder: &Path, rights: u32) -> Result<(), String> {
        let path = wide(folder);
        let (mut list, mut kept): (*mut ACL, _) = (null_mut(), null_mut());
        // SAFETY: every pointer is to a value that lives through the call; what Windows makes is freed.
        unsafe {
            let read = GetNamedSecurityInfoW(path.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), &mut list, null_mut(), &mut kept);
            if read != 0 {
                return Err(format!("The access list of {} cannot be read (fault {read})", folder.display()));
            }
            let result = if has(list, sid, rights) {
                Ok(())
            } else {
                let entry = EXPLICIT_ACCESS_W {
                    grfAccessPermissions: rights,
                    grfAccessMode: GRANT_ACCESS,
                    grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
                    Trustee: TRUSTEE_W {
                        pMultipleTrustee: null_mut(),
                        MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                        TrusteeForm: TRUSTEE_IS_SID,
                        TrusteeType: TRUSTEE_IS_UNKNOWN,
                        ptstrName: sid.0 as PWSTR,
                    },
                };
                let mut made: *mut ACL = null_mut();
                let mut fault = SetEntriesInAclW(1, &entry, list, &mut made);
                if fault == 0 {
                    fault = SetNamedSecurityInfoW(path.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), made, null_mut());
                    LocalFree(made.cast());
                }
                if fault == 0 { Ok(()) } else { Err(format!("Python could not be let into {} (fault {fault})", folder.display())) }
            };
            LocalFree(kept);
            result
        }
    }

    // SAFETY: `list` is a list Windows gave, or null.
    unsafe fn has(list: *const ACL, sid: &Sid, rights: u32) -> bool {
        if list.is_null() {
            return false;
        }
        let mut size: ACL_SIZE_INFORMATION = std::mem::zeroed();
        if GetAclInformation(list, (&raw mut size).cast(), size_of::<ACL_SIZE_INFORMATION>() as u32, AclSizeInformation) == 0 {
            return false;
        }
        (0..size.AceCount).any(|at| {
            let mut entry = null_mut();
            if GetAce(list, at, &mut entry) == 0 {
                return false;
            }
            let entry = entry as *const ACCESS_ALLOWED_ACE;
            // Kind 0 lets in.
            (*entry).Header.AceType == 0 && (*entry).Mask & rights == rights && EqualSid((&raw const (*entry).SidStart) as PSID, sid.0) != 0
        })
    }

    fn quoted(text: &str) -> String {
        format!("\"{text}\"")
    }

    pub fn start(python: &Path, runner: &Path, fonts: &Path, place: &Path) -> Result<Pipes, String> {
        let _ = std::fs::create_dir_all(place);
        let room = place.join(crate::tools::TMP_ROOM);
        let _ = std::fs::create_dir_all(&room);
        let root = runner.parent().ok_or("Python has no folder")?;
        let sid = container()?;
        let_in(&sid, root, FILE_GENERIC_READ | FILE_GENERIC_EXECUTE)?;
        let_in(&sid, place, FILE_GENERIC_READ | FILE_GENERIC_WRITE | FILE_GENERIC_EXECUTE | DELETE)?;

        let (their_input, input) = std::io::pipe().map_err(|fault| fault.to_string())?;
        let (output, their_output) = std::io::pipe().map_err(|fault| fault.to_string())?;
        let theirs: [HANDLE; 2] = [their_input.as_raw_handle(), their_output.as_raw_handle()];

        // Nothing of the environment of the user goes in but where Windows itself is.
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| String::from(r"C:\Windows"));
        let mut all: Vec<(String, String)> = settings(fonts, &room.display().to_string()).into_iter().map(|(name, value)| (name.to_string(), value)).collect();
        for (name, value) in [
            ("SystemRoot", system.clone()),
            ("PATH", format!(r"{system}\System32;{system}")),
            ("TEMP", room.display().to_string()),
            ("TMP", room.display().to_string()),
            ("USERPROFILE", place.display().to_string()),
            ("LOCALAPPDATA", room.display().to_string()),
        ] {
            all.push((name.into(), value));
        }
        all.sort_by_key(|(name, _)| name.to_uppercase());
        let mut environment: Vec<u16> = all.iter().flat_map(|(name, value)| wide(format!("{name}={value}"))).collect();
        environment.push(0);

        let mut line = wide(format!("{} -I {}", quoted(&python.display().to_string()), quoted(&runner.display().to_string())));
        let (program, folder) = (wide(python), wide(place));
        // SAFETY: the list of attributes, the handles and the texts live until the process is made, and
        // every handle that is opened is owned by a value that closes it.
        unsafe {
            for handle in theirs {
                if SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                    return Err(fault("The pipes cannot be handed over"));
                }
            }
            let job = CreateJobObjectW(null(), null());
            if job.is_null() {
                return Err(fault("Windows made no job"));
            }
            let job = OwnedHandle::from_raw_handle(job);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            limits.BasicLimitInformation.ActiveProcessLimit = 64;
            limits.JobMemoryLimit = memory() as usize;
            if SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) == 0 {
                return Err(fault("Windows took no limits for the job"));
            }

            let mut size = 0;
            InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut size);
            // Whole words, so the list stands where Windows wants it to.
            let mut space = vec![0usize; size.div_ceil(size_of::<usize>())];
            let list = space.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
            if InitializeProcThreadAttributeList(list, 2, 0, &mut size) == 0 {
                return Err(fault("Windows made no list for the process"));
            }
            let mut walls: SECURITY_CAPABILITIES = std::mem::zeroed();
            walls.AppContainerSid = sid.0;
            let set = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize, (&raw const walls).cast(), size_of_val(&walls), null_mut(), null()) != 0
                && UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, theirs.as_ptr().cast(), size_of_val(&theirs), null_mut(), null()) != 0;
            let mut start: STARTUPINFOEXW = std::mem::zeroed();
            start.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            start.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            start.StartupInfo.hStdInput = theirs[0];
            start.StartupInfo.hStdOutput = theirs[1];
            start.StartupInfo.hStdError = theirs[1];
            start.lpAttributeList = list;
            let mut made: PROCESS_INFORMATION = std::mem::zeroed();
            let began = set
                && CreateProcessW(
                    program.as_ptr(),
                    line.as_mut_ptr(),
                    null(),
                    null(),
                    1,
                    CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                    environment.as_ptr().cast(),
                    folder.as_ptr(),
                    &start.StartupInfo,
                    &mut made,
                ) != 0;
            let why = fault("Python could not be started in its app container");
            DeleteProcThreadAttributeList(list);
            if !began {
                return Err(why);
            }
            let (process, thread) = (OwnedHandle::from_raw_handle(made.hProcess), OwnedHandle::from_raw_handle(made.hThread));
            // It does not take a step before it is in the job.
            if AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) == 0 {
                let why = fault("Python could not be put into its job");
                TerminateProcess(process.as_raw_handle(), 1);
                return Err(why);
            }
            ResumeThread(thread.as_raw_handle());
            // Our copies of its ends go, so its end is seen.
            drop((their_input, their_output));
            Ok((Run { process, id: made.dwProcessId, _job: job }, Box::new(input), Box::new(output)))
        }
    }
}

#[cfg(not(any(unix, windows)))]
compile_error!("Live Python has no sandbox for this system");
