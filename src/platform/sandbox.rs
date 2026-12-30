//! Runs a helper program that may be fed hostile data, so it gets few rights.

use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::io::{Read, Write, pipe};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{
    E_FAIL, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0,
};
use windows::Win32::Security::{
    CreateRestrictedToken, CreateWellKnownSid, DISABLE_MAX_PRIVILEGE, PSID, SECURITY_MAX_SID_SIZE,
    SID_AND_ATTRIBUTES, SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY,
    TOKEN_DUPLICATE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel, WinLowLabelSid,
};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::*;
use windows::core::{Error, HSTRING, PCWSTR, PWSTR, Result};

/// Far more than the text of any picture.
const MAX_OUTPUT: u64 = 32 * 1024 * 1024;
const MAX_MEMORY: usize = 2 * 1024 * 1024 * 1024;
/// `SE_GROUP_INTEGRITY`, whose module is not worth another feature.
const INTEGRITY_GROUP: u32 = 0x20;

/// Runs `exe` with `arguments`, feeds it `input` and returns what it prints.
/// Fails when it cannot run, takes longer than `timeout`, prints too much or
/// reports a failure. It cannot change the user's files or start programs, and
/// it never outlives this process.
pub fn run(exe: &Path, arguments: &[&OsStr], input: Vec<u8>, timeout: Duration) -> Result<Vec<u8>> {
    let (stdin, mut to_child) = pipe()?;
    let (from_child, stdout) = pipe()?;
    let stderr = OpenOptions::new().write(true).open("NUL")?;
    let job = create_job()?;
    let process = start(
        exe,
        arguments,
        [stdin.into(), stdout.into(), stderr.into()],
        &job,
    )?;

    // Both pipes are served at once: a program may print before it read everything.
    let writer = thread::spawn(move || {
        // Fails when the program ends early, which its exit code tells better.
        let _ = to_child.write_all(&input);
    });
    let reader = thread::spawn(move || {
        let mut output = Vec::new();
        let result = from_child.take(MAX_OUTPUT + 1).read_to_end(&mut output);
        result.map(|_| output)
    });

    let timeout = u32::try_from(timeout.as_millis()).unwrap_or(INFINITE - 1);
    // SAFETY: the handle is open.
    let ended = unsafe { WaitForSingleObject(handle(&process), timeout) } == WAIT_OBJECT_0;
    // Ends the program if it still runs, which closes its pipes and so both threads.
    drop(job);
    let _ = writer.join();
    let output = reader.join().map_err(|_| failure("Reading stopped."))??;

    let mut code = 0;
    // SAFETY: the handle is open and `code` is valid for writing.
    unsafe { GetExitCodeProcess(handle(&process), &mut code) }?;
    if !ended {
        return Err(failure("The program took too long."));
    }
    if code != 0 {
        return Err(failure("The program reported a failure."));
    }
    if output.len() as u64 > MAX_OUTPUT {
        return Err(failure("The program printed too much."));
    }
    Ok(output)
}

fn failure(message: &str) -> Error {
    Error::new(E_FAIL, message)
}

fn handle(owner: &OwnedHandle) -> HANDLE {
    HANDLE(owner.as_raw_handle())
}

/// Closing the job ends the program in it.
fn create_job() -> Result<OwnedHandle> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
        | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    limits.BasicLimitInformation.ActiveProcessLimit = 1;
    limits.ProcessMemoryLimit = MAX_MEMORY;
    // SAFETY: the new handle gets one owner, and `limits` matches the class and size.
    unsafe {
        let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, PCWSTR::null())?.0);
        SetInformationJobObject(
            handle(&job),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )?;
        Ok(job)
    }
}

/// This user without privileges and at low integrity, which Windows keeps from
/// writing to nearly all files and from reaching into other programs.
fn low_token() -> Result<OwnedHandle> {
    let access = TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT;
    let mut sid = [0u32; SECURITY_MAX_SID_SIZE as usize / 4];
    let mut sid_size = SECURITY_MAX_SID_SIZE;
    // SAFETY: each new handle gets one owner, and `sid` is aligned, large enough
    // and outlives the label that points to it.
    unsafe {
        let mut own = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), access, &mut own)?;
        let own = OwnedHandle::from_raw_handle(own.0);
        let mut token = HANDLE::default();
        CreateRestrictedToken(
            handle(&own),
            DISABLE_MAX_PRIVILEGE,
            None,
            None,
            None,
            &mut token,
        )?;
        let token = OwnedHandle::from_raw_handle(token.0);

        let low = PSID(sid.as_mut_ptr().cast());
        CreateWellKnownSid(WinLowLabelSid, None, Some(low), &mut sid_size)?;
        let label = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: low,
                Attributes: INTEGRITY_GROUP,
            },
        };
        SetTokenInformation(
            handle(&token),
            TokenIntegrityLevel,
            (&raw const label).cast(),
            size_of_val(&label) as u32 + sid_size,
        )?;
        Ok(token)
    }
}

/// The only handles that the program inherits.
struct Inherited {
    list: LPPROC_THREAD_ATTRIBUTE_LIST,
    _memory: Vec<usize>,
    _handles: Box<[HANDLE; 3]>,
}

impl Inherited {
    fn new(handles: [HANDLE; 3]) -> Result<Self> {
        let handles = Box::new(handles);
        let mut size = 0;
        // SAFETY: the first call only asks for the size. The list and the handles
        // stay at their addresses on the heap for as long as this value lives.
        unsafe {
            let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
            let mut memory = vec![0usize; size.div_ceil(size_of::<usize>())];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(memory.as_mut_ptr().cast());
            InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)?;
            let inherited = Self {
                list,
                _memory: memory,
                _handles: handles,
            };
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                Some(inherited._handles.as_ptr().cast()),
                size_of::<[HANDLE; 3]>(),
                None,
                None,
            )?;
            Ok(inherited)
        }
    }
}

impl Drop for Inherited {
    fn drop(&mut self) {
        // SAFETY: the list was initialized and is deleted once.
        unsafe { DeleteProcThreadAttributeList(self.list) };
    }
}

/// `streams` are its input, output and error output.
fn start(
    exe: &Path,
    arguments: &[&OsStr],
    streams: [OwnedHandle; 3],
    job: &OwnedHandle,
) -> Result<OwnedHandle> {
    let token = low_token()?;
    let streams_raw = [&streams[0], &streams[1], &streams[2]].map(handle);
    for stream in streams_raw {
        // SAFETY: the handle is open.
        unsafe { SetHandleInformation(stream, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?;
    }
    let inherited = Inherited::new(streams_raw)?;
    let mut startup = STARTUPINFOEXW {
        lpAttributeList: inherited.list,
        ..Default::default()
    };
    startup.StartupInfo.cb = size_of_val(&startup) as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    [
        startup.StartupInfo.hStdInput,
        startup.StartupInfo.hStdOutput,
        startup.StartupInfo.hStdError,
    ] = streams_raw;
    let mut command_line = command_line(exe, arguments);
    let mut info = PROCESS_INFORMATION::default();
    // SAFETY: every pointer refers to a local that outlives the call, and both
    // new handles get one owner. The program runs only once the job limits it.
    unsafe {
        CreateProcessAsUserW(
            Some(handle(&token)),
            &HSTRING::from(exe),
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            true,
            // Without a console, whose host would count as a second process.
            CREATE_SUSPENDED | DETACHED_PROCESS | EXTENDED_STARTUPINFO_PRESENT,
            None,
            // Its own folder, so that it needs no paths to its files.
            &HSTRING::from(exe.parent().unwrap_or(exe)),
            &startup.StartupInfo,
            &mut info,
        )?;
        let process = OwnedHandle::from_raw_handle(info.hProcess.0);
        let thread = OwnedHandle::from_raw_handle(info.hThread.0);
        if let Err(e) = AssignProcessToJobObject(handle(job), info.hProcess) {
            let _ = TerminateProcess(handle(&process), 1);
            return Err(e);
        }
        if ResumeThread(handle(&thread)) == u32::MAX {
            return Err(Error::from_thread());
        }
        Ok(process)
    }
}

/// Quoted so that the program gets back exactly these arguments. Ends with a zero.
fn command_line(exe: &Path, arguments: &[&OsStr]) -> Vec<u16> {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    const SPACE: u16 = b' ' as u16;
    const TAB: u16 = b'\t' as u16;
    let mut line = Vec::new();
    for argument in std::iter::once(&exe.as_os_str()).chain(arguments) {
        if !line.is_empty() {
            line.push(SPACE);
        }
        let argument: Vec<u16> = argument.encode_wide().collect();
        let is_plain = |c: &u16| ![QUOTE, SPACE, TAB].contains(c);
        if !argument.is_empty() && argument.iter().all(is_plain) {
            line.extend(argument);
            continue;
        }
        line.push(QUOTE);
        let mut backslashes = 0;
        for c in argument {
            if c == QUOTE {
                // Backslashes count as such only before a quote, which needs one too.
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
            }
            backslashes = if c == BACKSLASH { backslashes + 1 } else { 0 };
            line.push(c);
        }
        line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
        line.push(QUOTE);
    }
    line.push(0);
    line
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    fn system(name: &str) -> PathBuf {
        let windows = std::env::var_os("SystemRoot").unwrap();
        PathBuf::from(windows).join("System32").join(name)
    }

    fn run_system(
        name: &str,
        arguments: &[&str],
        input: &[u8],
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        let arguments: Vec<&OsStr> = arguments.iter().map(OsStr::new).collect();
        run(&system(name), &arguments, input.to_vec(), timeout)
    }

    #[test]
    fn the_program_runs_with_low_rights() {
        let output = run_system("whoami.exe", &["/groups"], b"", LONG).unwrap();
        let output = String::from_utf8_lossy(&output).into_owned();
        assert!(output.contains("S-1-16-4096"), "{output}");
    }

    #[test]
    fn large_input_and_output_do_not_block_each_other() {
        let line = format!("{}\n", "x".repeat(63));
        let count = 4 * 1024 * 1024 / line.len();
        let output =
            run_system("findstr.exe", &["x"], line.repeat(count).as_bytes(), LONG).unwrap();
        assert_eq!(output.iter().filter(|&&b| b == b'\n').count(), count);
    }

    #[test]
    fn a_program_that_takes_too_long_is_ended() {
        let start = Instant::now();
        let limit = Duration::from_millis(300);
        assert!(run_system("ping.exe", &["-n", "30", "127.0.0.1"], b"", limit).is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_failure_is_reported() {
        assert!(run_system("findstr.exe", &["x"], b"nothing here\n", LONG).is_err());
        assert!(run_system("missing.exe", &[], b"", LONG).is_err());
    }

    #[test]
    fn it_cannot_start_other_programs() {
        // The same command works without a second program.
        assert!(run_system("cmd.exe", &["/c", "echo", "ok"], b"", LONG).is_ok());
        assert!(run_system("cmd.exe", &["/c", "whoami"], b"", LONG).is_err());
    }

    #[test]
    fn it_runs_in_its_own_folder() {
        let output = run_system("cmd.exe", &["/c", "cd"], b"", LONG).unwrap();
        let folder = String::from_utf8_lossy(&output).trim().to_lowercase();
        assert!(folder.ends_with("system32"), "{folder}");
    }

    #[test]
    fn arguments_are_quoted_the_way_windows_splits_them() {
        let line = |arguments: &[&str]| {
            let arguments: Vec<&OsStr> = arguments.iter().map(OsStr::new).collect();
            let line = command_line(Path::new(r"C:\a b\c.exe"), &arguments);
            String::from_utf16(&line[..line.len() - 1]).unwrap()
        };
        assert_eq!(line(&["-l", "eng"]), r#""C:\a b\c.exe" -l eng"#);
        assert_eq!(line(&[r"D:\x y\"]), r#""C:\a b\c.exe" "D:\x y\\""#);
        assert_eq!(line(&["", r"a\b"]), r#""C:\a b\c.exe" "" a\b"#);
        assert_eq!(line(&[r#"a\"b"#]), r#""C:\a b\c.exe" "a\\\"b""#);
    }

    #[test]
    fn handles_are_closed() {
        let _ = run_system("findstr.exe", &["x"], b"x\n", LONG);
        let before = open_kernel_handles();
        for _ in 0..100 {
            run_system("findstr.exe", &["x"], b"x\n", LONG).unwrap();
        }
        // Other tests run at the same time and hold a few of their own.
        assert!(open_kernel_handles() < before + 60);
    }

    fn open_kernel_handles() -> u32 {
        let mut count = 0;
        // SAFETY: a plain query about this process.
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.unwrap();
        count
    }
}
