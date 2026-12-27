// A process that ends with this program, however the program ends.
//
// A program that closes in order ends its servers itself. One that is killed, that crashes, or that
// the system ends for want of memory runs nothing any more, and a server it left behind would keep
// the memory of the graphics card while the next start loads a second one beside it.
//
// On Linux and macOS a small shell stands beside each process and waits at a pipe whose other end only
// this program has. The system closes that end when the program is gone, whatever ended it, and the
// shell then ends the process the way the program would have: it asks, waits the time given, and ends
// by force. The shell is in the group of processes the process leads. So the signals reach that group
// and nothing else, and no other process can be given the number of the process while the shell stands.
// The signal the kernel of Linux can send at the death of a parent is of no use here: it comes at the
// end of the thread that started the process, and not at the end of the program.
//
// On Windows the process is put in a job object that ends all that is in it when its last handle is
// closed, which the system does for a program that is gone.

use std::ops::{Deref, DerefMut};
use std::process::{Child, Command};
use std::time::Duration;

// A process that was started by `spawn`.
pub struct Tethered {
    child: Child,
    watch: Option<system::Watch>,
}

impl Tethered {
    // Whether the process has ended. The watch over it goes with it, and what it left in its group too.
    pub fn ended(&mut self) -> bool {
        let ended = !matches!(self.child.try_wait(), Ok(None));
        if ended {
            self.watch = None;
        }
        ended
    }
}

impl Deref for Tethered {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.child
    }
}

impl DerefMut for Tethered {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}

// Start a process that ends with this program. It has a group of its own, so what a terminal sends to
// the program does not reach it, and the program can end it in order. `given` is the time it has to end
// by itself after the program is gone.
pub fn spawn(command: &mut Command, given: Duration) -> std::io::Result<Tethered> {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    let child = command.spawn()?;
    // The watch is there for a crash, so the process runs without it when there can be none.
    let watch = system::Watch::over(&child, given)
        .map_err(|problem| {
            crate::proglog::note(
                crate::proglog::START,
                &format!("nothing ends process {} if the program crashes: {problem}", child.id()),
            )
        })
        .ok();
    Ok(Tethered { child, watch })
}

#[cfg(unix)]
mod system {
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    // $1 is the number of the process and of its group, $2 the seconds it is given. The signals the shell
    // does not take are the ones it sends, and the ones of a terminal. The last line ends the shell as well.
    const SCRIPT: &str = "trap '' HUP INT QUIT TERM
read -r gone
kill -TERM \"$1\"
left=$2
while [ \"$left\" -gt 0 ] && kill -0 \"$1\"; do
    sleep 1
    left=$((left - 1))
done
kill -KILL 0";

    pub struct Watch(Option<Child>);

    impl Watch {
        pub fn over(child: &Child, given: Duration) -> std::io::Result<Watch> {
            let shell = Command::new("/bin/sh")
                .args(["-c", SCRIPT, "autumn-natter-watch"])
                .args([child.id().to_string(), given.as_secs().to_string()])
                .current_dir("/")
                // The writing end is closed in every other program this one starts.
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .process_group(child.id() as i32)
                .spawn()?;
            Ok(Watch(Some(shell)))
        }
    }

    // The shell sees its pipe close and ends with what is left of the group. That is at once when the
    // process has ended, and nothing waits for it here when it has not.
    impl Drop for Watch {
        fn drop(&mut self) {
            if let Some(mut shell) = self.0.take() {
                drop(shell.stdin.take());
                std::thread::spawn(move || shell.wait());
            }
        }
    }
}

#[cfg(windows)]
mod system {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub struct Watch(HANDLE);

    // SAFETY: the handle of a job may be used and closed by any thread.
    unsafe impl Send for Watch {}

    impl Watch {
        // The system ends what is in the job at once, so no time can be given.
        pub fn over(child: &Child, _given: Duration) -> std::io::Result<Watch> {
            // SAFETY: the job has no name and the usual rights, and its handle is not inherited.
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if job.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            // From here on the handle is closed on every way out.
            let watch = Watch(job);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: the size is the one of the structure, and the child is still held by the caller.
            let done = unsafe {
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) != 0
                    && AssignProcessToJobObject(job, child.as_raw_handle()) != 0
            };
            if done {
                Ok(watch)
            } else {
                Err(std::io::Error::last_os_error())
            }
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            // SAFETY: the handle was made by this watch and is closed once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::path::{Path, PathBuf};
    use std::process::Stdio;
    use std::time::Instant;

    fn runs(pid: u32) -> bool {
        // A process that ended and was not waited for yet is listed with the letter of the dead.
        let listed = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
        let state = String::from_utf8_lossy(&listed.stdout);
        !state.trim().is_empty() && !state.trim().starts_with('Z')
    }

    fn within(seconds: u64, mut done: impl FnMut() -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(seconds);
        while !done() {
            if Instant::now() > until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    fn room(name: &str) -> PathBuf {
        let room = std::env::temp_dir().join(format!("natter-tether-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(&room).unwrap();
        room
    }

    fn number_in(place: &Path) -> u32 {
        assert!(within(20, || std::fs::read_to_string(place).is_ok_and(|text| text.ends_with('\n'))), "{}", place.display());
        std::fs::read_to_string(place).unwrap().trim().parse().unwrap()
    }

    fn shell(script: &str, place: &Path) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]).current_dir(place).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    }

    // One server ends when it is asked, one does not listen, and each has a process below it. The server is
    // started by a thread that ends, for a model is loaded by one.
    const LISTENS: &str = "trap 'echo asked > asked; exit 0' TERM; sleep 300 & echo $! > below; while :; do sleep 0.05; done";
    const DEAF: &str = "trap '' TERM; sleep 300 & echo $! > below; while :; do sleep 0.05; done";

    // The test starts itself as the program that is killed, and looks at what is left of it.
    #[test]
    fn a_program_that_is_killed_leaves_no_server_behind() {
        const NAME: &str = "tether::tests::a_program_that_is_killed_leaves_no_server_behind";
        if let Some(place) = std::env::var_os("NATTER_TETHER_TEST") {
            let place = PathBuf::from(place);
            let script = if place.ends_with("deaf") { DEAF } else { LISTENS };
            let from = place.clone();
            let server = std::thread::spawn(move || spawn(&mut shell(script, &from), Duration::from_secs(3)).unwrap());
            let server = server.join().unwrap();
            // A program started later must not keep the pipe of the watch open. It is not tethered, so it
            // stays, as anything the user started does.
            let other = Command::new("sleep").arg("300").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
            println!("\nSTARTED {} {}", server.id(), other.id());
            std::thread::sleep(Duration::from_secs(60));
            return;
        }
        let room = room("killed");
        for kind in ["listens", "deaf"] {
            let place = room.join(kind);
            std::fs::create_dir_all(&place).unwrap();
            let mut program = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--nocapture"])
                .env("NATTER_TETHER_TEST", &place)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let mut lines = std::io::BufReader::new(program.stdout.take().unwrap()).lines().map_while(Result::ok);
            let said = lines.find(|line| line.starts_with("STARTED")).unwrap();
            let numbers: Vec<u32> = said.split(' ').skip(1).map(|word| word.parse().unwrap()).collect();
            let (server, other, below) = (numbers[0], numbers[1], number_in(&place.join("below")));
            std::thread::sleep(Duration::from_millis(300));
            assert!(runs(server) && runs(below), "{kind}: the server runs as long as the program does");

            let killed = Instant::now();
            program.kill().unwrap();
            program.wait().unwrap();
            assert!(within(20, || !runs(server) && !runs(below)), "{kind}: the server outlived the program");
            let took = killed.elapsed();
            if kind == "deaf" {
                assert!(took > Duration::from_secs(2), "{kind}: it was given its time: {took:?}");
            } else {
                assert!(place.join("asked").exists(), "{kind}: it was asked first");
            }
            assert!(runs(other), "{kind}: a program that is not tethered is let be");
            crate::util::kill_pid(other);
        }
        let _ = std::fs::remove_dir_all(room);
    }

    // The watch goes with the process it watches, and the watch over one server never ends another.
    #[test]
    fn the_watch_goes_with_its_server() {
        let room = room("goes");
        let (one, two) = (room.join("one"), room.join("two"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        let mut first = spawn(&mut shell(DEAF, &one), Duration::ZERO).unwrap();
        let mut second = spawn(&mut shell(DEAF, &two), Duration::ZERO).unwrap();
        let below = number_in(&one.join("below"));
        let group = |leader: u32| {
            let listed = Command::new("ps").args(["-A", "-o", "pgid=,args="]).output().unwrap();
            let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
            let ours = |line: &&str| line.split_whitespace().next() == Some(leader.to_string().as_str());
            listed.lines().filter(ours).filter(|line| line.contains("autumn-natter-watch")).count()
        };
        assert!(!first.ended() && !second.ended());
        assert_eq!((group(first.id()), group(second.id())), (1, 1));

        first.kill().unwrap();
        assert!(within(20, || first.ended()));
        assert!(within(20, || group(first.id()) == 0), "the watch is gone");
        assert!(within(20, || !runs(below)), "and what the server left went with it");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!second.ended() && group(second.id()) == 1, "the other server is not touched");

        // A server that is let go of without having been ended does not run on.
        let (left, below) = (second.id(), number_in(&two.join("below")));
        drop(second);
        assert!(within(20, || !runs(left) && !runs(below)));
        let _ = std::fs::remove_dir_all(room);
    }
}
