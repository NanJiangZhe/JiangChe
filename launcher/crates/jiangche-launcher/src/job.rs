//! Runs a list of commands one after the other on a background thread, streaming their output
//! lines to the window. A step that exits non-zero ends the list; the exit code is reported.
//! A step with a log file (the game) is started detached instead: its output goes to that file
//! and the list ends with `Event::Detached` once the game is up. A job can be cancelled: the
//! running command is killed and the list ends with `Event::Cancelled`.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::detached;
use crate::progress::LineSplitter;

/// What the window receives from a job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A step is starting.
    Started(String),
    /// One line of a step's output (stdout or stderr).
    Line(String),
    /// The list ended: exit code of the last step run (0 when all passed).
    Finished(i32),
    /// A step could not be started.
    Failed(String),
    /// The game is running on its own (process id, log file): the launcher may close.
    Detached { pid: u32, log: PathBuf },
    /// The user cancelled: the running command was stopped and no further step ran.
    Cancelled,
}

/// How often a running command is looked at for its end or a cancel.
const WAIT_POLL: Duration = Duration::from_millis(100);

/// One command of a job, with the name the window shows for it.
pub struct Step {
    pub label: String,
    pub command: Command,
    /// `Some(log)`: start detached, with the output written to `log` (see `detached`).
    pub detach_log: Option<PathBuf>,
    /// Runs after the command exits 0 (e.g. writes the warm marker); an error is shown as a line.
    pub after: Option<AfterSuccess>,
    /// Asked just before the step starts; `false` skips it (e.g. a warm decided after a build).
    pub run_if: Option<RunIf>,
    /// Non-blocking step: continue even on failure (e.g. prewarm; remaining pipelines compile on demand).
    pub advisory: bool,
    /// Set when the user clicks Skip: stops this step immediately and continues to the next.
    pub skip: Option<Arc<AtomicBool>>,
    /// In-process step run directly inside the launcher (e.g. RAM cleanup); returns a log line.
    pub action: Option<Action>,
}

/// An in-process step: what it did (a line for the log), or why it failed.
pub type Action = Box<dyn FnOnce() -> Result<Option<String>, String> + Send>;

/// A hook run after a successful step.
pub type AfterSuccess = Box<dyn FnOnce() -> Result<(), String> + Send>;

/// A check made when the step is reached: `false` skips the step.
pub type RunIf = Box<dyn FnOnce() -> bool + Send>;

impl Step {
    /// A step whose output is forwarded to the window.
    pub fn new(label: impl Into<String>, command: Command) -> Self {
        Step {
            label: label.into(),
            command,
            detach_log: None,
            after: None,
            run_if: None,
            advisory: false,
            skip: None,
            action: None,
        }
    }

    /// The game: started detached, its output in `log`.
    pub fn detached(label: impl Into<String>, command: Command, log: PathBuf) -> Self {
        Step {
            detach_log: Some(log),
            ..Step::new(label, command)
        }
    }

    /// Adds a hook to run once the step succeeded.
    pub fn with_after(mut self, hook: AfterSuccess) -> Self {
        self.after = Some(hook);
        self
    }

    /// Runs the step only if `check` says so when the step is reached.
    pub fn with_run_if(mut self, check: RunIf) -> Self {
        self.run_if = Some(check);
        self
    }

    /// Marks this step advisory: failure logs a warning and continues, while `after` still runs.
    /// (so the next launch does not repeat it needlessly).
    pub fn advisory(mut self) -> Self {
        self.advisory = true;
        self
    }

    /// Flag set when the user clicks Skip: stops this step and treats it as done.
    pub fn with_skip(mut self, flag: Arc<AtomicBool>) -> Self {
        self.skip = Some(flag);
        self
    }

    /// An in-process step (no subprocess; the `command` field is a placeholder).
    pub fn action(label: impl Into<String>, action: Action) -> Self {
        Self {
            action: Some(action),
            ..Step::new(label, Command::new("action"))
        }
    }
}

/// How one command ended.
enum Done {
    /// It exited (0 or not).
    Code(i32),
    /// The whole job was cancelled: nothing after it runs.
    Cancelled,
    /// The player skipped this step alone: treat it as done and go on.
    Skipped,
}

/// Starts the steps on a thread; events go to `tx`. Returns the thread to join when wanted.
#[cfg(test)]
pub fn spawn(steps: Vec<Step>, tx: Sender<Event>) -> JoinHandle<()> {
    spawn_cancellable(steps, tx, Arc::new(AtomicBool::new(false)))
}

/// As `spawn`, stopping when `cancel` turns true: the running command is killed, the steps after
/// it never start. A game already started detached is left running (it belongs to the player).
pub fn spawn_cancellable(
    steps: Vec<Step>,
    tx: Sender<Event>,
    cancel: Arc<AtomicBool>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let code = run_steps(steps, &tx, &cancel);
        // The window may have closed: nothing to report to then.
        let _ = tx.send(code);
    })
}

fn run_steps(steps: Vec<Step>, tx: &Sender<Event>, cancel: &AtomicBool) -> Event {
    for step in steps {
        if cancel.load(Ordering::Relaxed) {
            return Event::Cancelled;
        }
        let mut step = step;
        if let Some(check) = step.run_if.take()
            && !check()
        {
            let _ = tx.send(Event::Line(format!("{}: no changes detected, skipped", step.label)));
            continue;
        }
        let _ = tx.send(Event::Started(step.label.clone()));
        let (advisory, skip) = (step.advisory, step.skip.take());
        let label = step.label.clone();
        // In-process step (no child process to wait on).
        if let Some(action) = step.action.take() {
            match action() {
                Ok(line) => {
                    if let Some(line) = line {
                        let _ = tx.send(Event::Line(line));
                    }
                    if let Some(hook) = step.after.take()
                        && let Err(error) = hook()
                    {
                        let _ = tx.send(Event::Line(format!("Warning: {error}")));
                    }
                    // Do not emit `Finished` for an intermediate step; that signals the whole job ended.
                    // More steps (e.g. launching the game) may still follow.
                    continue;
                }
                Err(error) if advisory => {
                    let _ = tx.send(Event::Line(format!("{label}: incomplete ({error}), continuing")));
                    continue;
                }
                Err(error) => return Event::Failed(format!("{label}: {error}")),
            }
        }
        let outcome = match step.detach_log {
            Some(log) => run_detached(step.command, log, tx),
            None => match run_one(step.command, tx, cancel, skip.as_deref()) {
                Ok(Done::Code(code)) => Ok(Event::Finished(code)),
                Ok(Done::Cancelled) => return Event::Cancelled,
                Ok(Done::Skipped) => {
                    let _ = tx.send(Event::Line(format!("{label}: skipped")));
                    // Same as above: only this step was skipped, not the whole job.
                    continue;
                }
                Err(error) => Err(error.to_string()),
            },
        };
        match outcome {
            Ok(Event::Finished(code)) => {
                if code != 0 {
                    if !advisory {
                        return Event::Finished(code);
                    }
                    // Non-fatal: the engine will compile remaining pipelines on demand in game.
                    let _ = tx.send(Event::Line(format!(
                        "{label}: exited early (code {code}); launching game and compiling remaining pipelines on demand"
                    )));
                }
                if let Some(hook) = step.after
                    && let Err(error) = hook()
                {
                    let _ = tx.send(Event::Line(format!("Warning: {error}")));
                }
            }
            Ok(event) => return event,
            Err(error) => return Event::Failed(format!("{label}: {error}")),
        }
    }
    Event::Finished(0)
}

/// Clean up any stale engine process left behind by a hang or crash so the new instance
/// does not hit `os error 32` on DirectStorage cache or session lock files.
fn cleanup_stale_game_processes(tx: &Sender<Event>) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut killed_any = false;
        for name in ["JiangCheEngine.exe", "JiangCheVI.exe", "larp.exe"] {
            if let Ok(status) = Command::new("taskkill")
                .args(["/F", "/T", "/IM", name])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                && status.success()
            {
                killed_any = true;
            }
        }
        if killed_any {
            let _ = tx.send(Event::Line(
                "Cleaned up stale engine process to release DirectStorage cache and session locks.".to_string(),
            ));
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
    #[cfg(not(windows))]
    let _ = tx;
}

/// Starts the game detached and waits for it to be up. Its output goes to `log`, which the
/// window shows; a game that ends at once reports its exit code.
fn run_detached(command: Command, log: PathBuf, tx: &Sender<Event>) -> Result<Event, String> {
    cleanup_stale_game_processes(tx);
    let _ = tx.send(Event::Line(format!("Game log: {}", log.display())));
    let mut child = detached::spawn_game(command, &log).map_err(|e| e.to_string())?;
    match detached::wait_until_up(&mut child, detached::UP_WAIT).map_err(|e| e.to_string())? {
        Ok(()) => Ok(Event::Detached {
            pid: child.id(),
            log,
        }),
        Err(code) => {
            let _ = tx.send(Event::Line(format!(
                "Game exited immediately after launch with code {code}."
            )));
            Ok(Event::Finished(code))
        }
    }
}

#[cfg(windows)]
struct ProcessTreeJob(*mut std::ffi::c_void);

#[cfg(windows)]
impl ProcessTreeJob {
    fn create_and_assign(child: &std::process::Child) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;

        #[repr(C)]
        struct BasicLimitInfo {
            per_process_user_time_limit: i64,
            per_job_user_time_limit: i64,
            limit_flags: u32,
            minimum_working_set_size: usize,
            maximum_working_set_size: usize,
            active_process_limit: u32,
            affinity: usize,
            priority_class: u32,
            scheduling_class: u32,
        }

        #[repr(C)]
        struct IoCounters {
            read_operation_count: u64,
            write_operation_count: u64,
            other_operation_count: u64,
            read_transfer_count: u64,
            write_transfer_count: u64,
            other_transfer_count: u64,
        }

        #[repr(C)]
        struct ExtendedLimitInfo {
            basic_limit_information: BasicLimitInfo,
            io_info: IoCounters,
            process_memory_limit: usize,
            job_memory_limit: usize,
            peak_process_memory_used: usize,
            peak_job_memory_used: usize,
        }

        const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;
        const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateJobObjectW(
                attrs: *mut std::ffi::c_void,
                name: *const u16,
            ) -> *mut std::ffi::c_void;
            fn SetInformationJobObject(
                job: *mut std::ffi::c_void,
                info_class: u32,
                info: *const std::ffi::c_void,
                info_len: u32,
            ) -> i32;
            fn AssignProcessToJobObject(
                job: *mut std::ffi::c_void,
                process: *mut std::ffi::c_void,
            ) -> i32;
            fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        }

        unsafe {
            let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: ExtendedLimitInfo = std::mem::zeroed();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok_set = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                (&info as *const ExtendedLimitInfo).cast(),
                std::mem::size_of::<ExtendedLimitInfo>() as u32,
            );
            if ok_set == 0 {
                CloseHandle(job);
                return None;
            }
            let ok_assign = AssignProcessToJobObject(job, child.as_raw_handle());
            if ok_assign == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Self(job))
        }
    }
}

#[cfg(windows)]
impl Drop for ProcessTreeJob {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        }
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
            self.0 = std::ptr::null_mut();
        }
    }
}

/// Runs one command, forwarding both of its streams line by line; reports its exit code, or that
/// it was cancelled/skipped. On Windows, the child is bound to a Job Object with
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, so cancelling, skipping, or launcher exit terminates the
/// entire process tree (including grandchild `larp.exe` during shader preload) without leaking
/// hidden background processes or hanging stdout/stderr pipes.
fn run_one(
    mut command: Command,
    tx: &Sender<Event>,
    cancel: &AtomicBool,
    skip: Option<&AtomicBool>,
) -> std::io::Result<Done> {
    let mut child = crate::noconsole::hide_console(&mut command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    #[cfg(windows)]
    let _job = ProcessTreeJob::create_and_assign(&child);
    let readers: Vec<JoinHandle<()>> = [
        child
            .stdout
            .take()
            .map(|s| forward(Box::new(s), tx.clone())),
        child
            .stderr
            .take()
            .map(|s| forward(Box::new(s), tx.clone())),
    ]
    .into_iter()
    .flatten()
    .collect();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            #[cfg(windows)]
            drop(_job);
            return Ok(Done::Cancelled);
        }
        if skip.is_some_and(|skip| skip.load(Ordering::Relaxed)) {
            let _ = child.kill();
            let _ = child.wait();
            #[cfg(windows)]
            drop(_job);
            return Ok(Done::Skipped);
        }
        std::thread::sleep(WAIT_POLL);
    };
    #[cfg(windows)]
    drop(_job);
    for reader in readers {
        let _ = reader.join();
    }
    // A process killed without an exit code counts as failed, as the PowerShell launcher did.
    Ok(Done::Code(status.code().unwrap_or(1)))
}

fn forward(mut stream: Box<dyn Read + Send>, tx: Sender<Event>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut splitter = LineSplitter::default();
        let mut buffer = [0u8; 4096];
        while let Ok(read) = stream.read(&mut buffer) {
            if read == 0 {
                break;
            }
            for line in splitter.push(&buffer[..read]) {
                let _ = tx.send(Event::Line(line));
            }
        }
        if let Some(line) = splitter.finish() {
            let _ = tx.send(Event::Line(line));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn collect(steps: Vec<Step>) -> Vec<Event> {
        let (tx, rx) = mpsc::channel();
        spawn(steps, tx).join().expect("job thread");
        rx.try_iter().collect()
    }

    #[cfg(windows)]
    fn shell(line: &str) -> Command {
        let mut command = Command::new("cmd");
        command.args(["/C", line]);
        command
    }

    #[cfg(windows)]
    #[test]
    fn steps_run_in_order_and_their_output_is_forwarded() {
        let events = collect(vec![
            Step::new("one", shell("echo first")),
            Step::new("two", shell("echo second")),
        ]);
        assert_eq!(events.first(), Some(&Event::Started("one".into())));
        assert!(events.contains(&Event::Line("first".into())));
        assert!(events.contains(&Event::Started("two".into())));
        assert_eq!(events.last(), Some(&Event::Finished(0)));
    }

    #[cfg(windows)]
    #[test]
    fn a_step_whose_check_says_no_is_skipped_and_the_next_one_runs() {
        let events = collect(vec![
            Step::new("skipped", shell("echo never")).with_run_if(Box::new(|| false)),
            Step::new("kept", shell("echo yes")).with_run_if(Box::new(|| true)),
        ]);
        assert!(!events.contains(&Event::Started("skipped".into())));
        assert!(events.contains(&Event::Line("skipped: no changes detected, skipped".into())));
        assert!(events.contains(&Event::Line("yes".into())));
        assert_eq!(events.last(), Some(&Event::Finished(0)));
    }

    #[cfg(windows)]
    #[test]
    fn a_failing_step_stops_the_list_with_its_exit_code() {
        let events = collect(vec![
            Step::new("bad", shell("exit 3")),
            Step::new("never", shell("echo nope")),
        ]);
        assert_eq!(events.last(), Some(&Event::Finished(3)));
        assert!(!events.iter().any(|e| *e == Event::Started("never".into())));
    }

    #[cfg(windows)]
    #[test]
    fn a_cancelled_job_kills_its_step_and_runs_nothing_after() {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let mut slow = Command::new(std::env::current_exe().expect("exe"));
        slow.args(["--ignored", "--exact", "detached::tests::sleeper"]);
        let handle = spawn_cancellable(
            vec![
                Step::new("slow", slow),
                Step::new("never", shell("echo nope")),
            ],
            tx,
            Arc::clone(&cancel),
        );
        std::thread::sleep(Duration::from_millis(300));
        cancel.store(true, Ordering::Relaxed);
        let started = std::time::Instant::now();
        handle.join().expect("job thread");
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "stopped quickly"
        );
        let events: Vec<Event> = rx.try_iter().collect();
        assert_eq!(events.last(), Some(&Event::Cancelled));
        assert!(!events.contains(&Event::Started("never".into())));
    }

    #[test]
    fn a_job_cancelled_before_it_starts_runs_nothing() {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(true));
        spawn_cancellable(
            vec![Step::new(
                "ghost",
                Command::new("anyxboxx-no-such-program-xyz"),
            )],
            tx,
            cancel,
        )
        .join()
        .expect("job thread");
        let events: Vec<Event> = rx.try_iter().collect();
        assert_eq!(events, vec![Event::Cancelled]);
    }

    #[test]
    fn a_missing_program_is_reported_as_failed() {
        let events = collect(vec![Step::new(
            "ghost",
            Command::new("anyxboxx-no-such-program-xyz"),
        )]);
        assert!(matches!(events.last(), Some(Event::Failed(m)) if m.starts_with("ghost:")));
    }

    /// Prewarming is best-effort: even on non-zero exit the game still launches and `after` runs.
    /// Otherwise every subsequent launch would try to prewarm again from scratch.
    #[cfg(windows)]
    #[test]
    fn an_advisory_step_that_fails_still_runs_the_next_one_and_its_hook() {
        let ran = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let flag = Arc::clone(&ran);
        spawn(
            vec![
                Step::new("warm", shell("exit 1"))
                    .advisory()
                    .with_after(Box::new(move || {
                        flag.store(true, Ordering::Relaxed);
                        Ok(())
                    })),
                Step::new("game", shell("echo started")),
            ],
            tx,
        )
        .join()
        .expect("job thread");
        let events: Vec<Event> = rx.try_iter().collect();
        assert!(ran.load(Ordering::Relaxed), "hook runs even on advisory failure");
        assert!(events.contains(&Event::Line("started".into())), "game still launches");
        assert_eq!(events.last(), Some(&Event::Finished(0)));
        assert!(events.iter().any(
            |e| matches!(e, Event::Line(line) if line.contains("on demand"))
        ));
    }

    /// Clicking Skip stops this step immediately, counts it as done, and moves on.
    #[cfg(windows)]
    #[test]
    fn a_skipped_step_counts_as_done_and_the_next_one_runs() {
        let skip = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let flag = Arc::clone(&skip);
        let started = std::time::Instant::now();
        let handle = spawn(
            vec![
                Step::new("warm", shell("ping -n 30 127.0.0.1 >nul")).with_skip(flag),
                Step::new("game", shell("echo started")),
            ],
            tx,
        );
        std::thread::sleep(Duration::from_millis(400));
        skip.store(true, Ordering::Relaxed);
        handle.join().expect("job thread");
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "skip should take effect immediately without waiting for the step to end"
        );
        let events: Vec<Event> = rx.try_iter().collect();
        assert!(events.contains(&Event::Line("warm: skipped".into())));
        assert!(events.contains(&Event::Line("started".into())));
        assert_eq!(events.last(), Some(&Event::Finished(0)));
    }

    #[test]
    fn a_detached_game_that_ends_at_once_reports_its_exit_code_and_log() {
        let dir = tempfile::tempdir().expect("tempdir");
        let log = dir.path().join("game.log");
        let mut command = Command::new(std::env::current_exe().expect("exe"));
        command.arg("--definitely-not-a-test-name-xyz");
        let events = collect(vec![Step::detached("game", command, log.clone())]);
        assert!(events.contains(&Event::Line(format!("Game log: {}", log.display()))));
        assert!(matches!(events.last(), Some(Event::Finished(code)) if *code != 0));
    }
}
