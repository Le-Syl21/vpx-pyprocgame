//! Windows: the program of a game is started in an AppContainer, the box of the applications of the Microsoft Store. It
//! reads and writes only the folders it is given, and has no network. It starts no other program, and a job limits its
//! memory, its processors and its priority.
use super::{Order, Program, Taken};
use common::{Level, log};
use std::{
    ffi::{OsStr, OsString, c_void},
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{HANDLE, HANDLE_FLAG_INHERIT, LocalFree, SetHandleInformation, WAIT_TIMEOUT},
        Security::{
            ACCESS_ALLOWED_ACE, ACE_HEADER, ACL,
            Authorization::{ConvertStringSidToSidW, EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, SE_FILE_OBJECT, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W},
            DACL_SECURITY_INFORMATION, EqualSid, FreeSid, GetAce,
            Isolation::{CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName},
            PSID, SECURITY_CAPABILITIES, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        },
        System::{
            JobObjects::{
                CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_AFFINITY, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PRIORITY_CLASS,
                JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
            },
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{
                BELOW_NORMAL_PRIORITY_CLASS, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DETACHED_PROCESS, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, GetExitCodeProcess, GetProcessAffinityMask,
                GetProcessIoCounters, IO_COUNTERS, InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
            },
        },
    },
    core::HRESULT,
};

/// To read a file, and to run it: for the folder of the plugin.
const READ_AND_RUN: u32 = 0x0012_00a9;
const READ: u32 = 0x0012_0089;
/// To read, write and delete. Not to run: Windows loads no library from the folder of a game.
const CHANGE: u32 = 0x0013_019f;
/// "All the application packages": every box of this computer.
const ALL_BOXES: &str = "S-1-15-2-1";
const ALREADY_EXISTS: HRESULT = 0x8007_00b7_u32 as i32;
const ONLY_THIS_PROCESS: u32 = 1;

pub struct Process {
    handle: OwnedHandle,
    killed: bool,
    /// Closed, it ends the program: nothing is left when VPX closes, or crashes
    _job: OwnedHandle,
}
impl Process {
    pub fn kill(&mut self) {
        self.killed = true;
        // SAFETY: a program of ours
        unsafe { TerminateProcess(self.handle.as_raw_handle(), 1) };
    }
    /// None while it runs, then its code, None when it was killed.
    pub fn ended(&mut self) -> Option<Option<i32>> {
        let mut code = 0;
        // SAFETY: a program of ours, and a number to fill
        unsafe {
            if WaitForSingleObject(self.handle.as_raw_handle(), 0) == WAIT_TIMEOUT {
                return None;
            }
            GetExitCodeProcess(self.handle.as_raw_handle(), &mut code);
        }
        Some((!self.killed).then_some(code as i32))
    }
    /// `piped`: what the program wrote in its pipe, that Windows counts with the files.
    pub fn taken(&self, piped: u64) -> Taken {
        let mut m = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        let mut io = IO_COUNTERS::default();
        // SAFETY: a program of ours, and structures to fill
        unsafe {
            K32GetProcessMemoryInfo(self.handle.as_raw_handle(), &mut m, m.cb);
            GetProcessIoCounters(self.handle.as_raw_handle(), &mut io);
        }
        Taken { memory: m.PagefileUsage as u64, disk: io.WriteTransferCount.saturating_sub(piped) }
    }
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}
/// A path as all the functions of Windows accept it.
fn plain(path: &Path) -> &OsStr {
    let text = path.as_os_str();
    text.to_str().and_then(|t| t.strip_prefix(r"\\?\")).filter(|t| !t.starts_with("UNC")).map_or(text, OsStr::new)
}
fn failed(what: &str, code: u32) -> io::Error {
    let e = io::Error::from_raw_os_error(code as i32);
    io::Error::new(e.kind(), format!("{what}: {e}"))
}
fn last(what: &str) -> io::Error {
    let e = io::Error::last_os_error();
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// Who gets a right: the box of a game, or all of them.
struct Sid(PSID, unsafe extern "system" fn(PSID) -> *mut c_void);
impl Sid {
    /// Each game has its own box: it does not read what the others write.
    fn of_game(folder: &Path) -> io::Result<Self> {
        let hash = plain(folder).to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        let name = wide(format!("VpxPyProcGame.{hash:016x}"));
        let text = wide("P-ROC game for Visual Pinball X");
        let mut sid = null_mut();
        // SAFETY: texts that end by NUL, and a place for the result
        let r = unsafe {
            match CreateAppContainerProfile(name.as_ptr(), text.as_ptr(), text.as_ptr(), null(), 0, &mut sid) {
                ALREADY_EXISTS => DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid),
                r => r,
            }
        };
        if r < 0 { Err(failed("AppContainer", r as u32)) } else { Ok(Self(sid, FreeSid)) }
    }
    fn of_all() -> io::Result<Self> {
        let mut sid = null_mut();
        // SAFETY: as above
        if unsafe { ConvertStringSidToSidW(wide(ALL_BOXES).as_ptr(), &mut sid) } == 0 {
            return Err(last("SID"));
        }
        Ok(Self(sid, LocalFree))
    }
}
impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: given by the matching function
        unsafe { (self.1)(self.0) };
    }
}

/// The rights of a file, as Windows gives them: freed at the end.
struct Rights {
    list: *mut ACL,
    all: *mut c_void,
}
impl Rights {
    fn of(path: &[u16]) -> io::Result<Self> {
        let (mut list, mut all) = (null_mut(), null_mut());
        // SAFETY: a text that ends by NUL, and places for the results
        match unsafe { GetNamedSecurityInfoW(path.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), &mut list, null_mut(), &mut all) } {
            0 => Ok(Self { list, all }),
            e => Err(failed("rights", e)),
        }
    }
    fn has(&self, who: &Sid, what: u32) -> bool {
        const ALLOWED: u8 = 0;
        const FOR_CHILDREN_ONLY: u8 = 8;
        if self.list.is_null() {
            return true; // Everything is allowed to everybody
        }
        // SAFETY: the list is alive, and each of its entries says its kind
        unsafe {
            (0..u32::from((*self.list).AceCount)).any(|n| {
                let mut entry = null_mut();
                if GetAce(self.list, n, &mut entry) == 0 {
                    return false;
                }
                let head = *entry.cast::<ACE_HEADER>();
                let entry = entry.cast::<ACCESS_ALLOWED_ACE>();
                head.AceType == ALLOWED && head.AceFlags & FOR_CHILDREN_ONLY == 0 && (*entry).Mask & what == what && EqualSid((&raw mut (*entry).SidStart).cast(), who.0) != 0
            })
        }
    }
}
impl Drop for Rights {
    fn drop(&mut self) {
        // SAFETY: given by GetNamedSecurityInfoW
        unsafe { LocalFree(self.all) };
    }
}

/// Has everything in this folder that right already? What was moved there, and not copied, kept its own.
fn all_have(folder: &Path, who: &Sid, what: u32) -> bool {
    if !Rights::of(&wide(plain(folder))).is_ok_and(|r| r.has(who, what)) {
        return false;
    }
    let Ok(files) = std::fs::read_dir(folder) else { return true };
    files.flatten().all(|f| match f.file_type() {
        Ok(t) if t.is_dir() => all_have(&f.path(), who, what),
        Ok(t) if t.is_file() => Rights::of(&wide(plain(&f.path()))).is_ok_and(|r| r.has(who, what)),
        _ => true, // A link: what it leads to is not for the game
    })
}

/// Gives a right on a folder, and on everything in it. Long the first time, then it is there for ever.
fn open(folder: &Path, who: &Sid, what: u32) -> io::Result<()> {
    if all_have(folder, who, what) {
        return Ok(());
    }
    let path = wide(plain(folder));
    let rights = Rights::of(&path)?;
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: what,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W { TrusteeForm: TRUSTEE_IS_SID, TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP, ptstrName: who.0.cast(), ..Default::default() },
    };
    let mut list = null_mut();
    // SAFETY: the entry, the old list and the path live until the end of the calls; the new list is freed
    let error = unsafe {
        match SetEntriesInAclW(1, &entry, rights.list, &mut list) {
            0 => {
                let e = SetNamedSecurityInfoW(path.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), list, null());
                LocalFree(list.cast());
                e
            }
            e => e,
        }
    };
    if error == 0 { Ok(()) } else { Err(failed(&format!("The rights of {}", folder.display()), error)) }
}

/// The box of the game, with its folders open.
fn container(order: &Order) -> io::Result<Sid> {
    let game = Sid::of_game(&order.folder)?;
    let plugin = order.program.parent().unwrap_or(&order.folder);
    open(plugin, &Sid::of_all()?, READ_AND_RUN)?;
    order.read.iter().filter(|p| *p != plugin).try_for_each(|p| open(p, &game, READ))?;
    order.write.iter().try_for_each(|p| open(p, &game, CHANGE))?;
    Ok(game)
}

/// What the program may take, and nothing of the screen, the clipboard or the session.
fn job(order: &Order) -> io::Result<OwnedHandle> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    let basic = &mut limits.BasicLimitInformation;
    basic.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_PRIORITY_CLASS | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    basic.ActiveProcessLimit = ONLY_THIS_PROCESS;
    basic.PriorityClass = BELOW_NORMAL_PRIORITY_CLASS;
    limits.ProcessMemoryLimit = order.limits.memory as usize;
    let (mut ours, mut system) = (0, 0);
    // SAFETY: structures that live until the end of the calls, with their sizes
    unsafe {
        // One processor out of two, and two at least: whatever the game does, the others are for the table
        if GetProcessAffinityMask(GetCurrentProcess(), &mut ours, &mut system) != 0 && ours.count_ones() > 2 {
            let half = (0..usize::BITS).filter(|n| ours >> n & 1 == 1).step_by(2).fold(0, |m, n| m | 1 << n);
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_AFFINITY;
            limits.BasicLimitInformation.Affinity = half;
        }
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return Err(last("job"));
        }
        let job = OwnedHandle::from_raw_handle(job);
        if SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) == 0 {
            return Err(last("limits"));
        }
        let screen = JOBOBJECT_BASIC_UI_RESTRICTIONS { UIRestrictionsClass: 0xff };
        if SetInformationJobObject(job.as_raw_handle(), JobObjectBasicUIRestrictions, (&raw const screen).cast(), size_of_val(&screen) as u32) == 0 {
            return Err(last("limits of the screen"));
        }
        Ok(job)
    }
}

pub fn launch(order: &Order, mut variables: Vec<(OsString, OsString)>) -> io::Result<Program> {
    let sid = container(order).inspect_err(|e| log(Level::Warning, &format!("Isolation: {e}"))).ok();
    // Windows wants them in order
    variables.sort_by_key(|(k, _)| k.to_ascii_uppercase());
    let environment: Vec<u16> = variables.iter().flat_map(|(k, v)| k.encode_wide().chain([u16::from(b'=')]).chain(v.encode_wide()).chain([0])).chain([0]).collect();
    match start(order, &environment, sid.as_ref()) {
        // Wine, for instance, knows nothing of these boxes
        Err(e) if sid.is_some() => {
            log(Level::Warning, &format!("Isolation: {e}"));
            start(order, &environment, None)
        }
        r => r,
    }
}

fn start(order: &Order, environment: &[u16], sid: Option<&Sid>) -> io::Result<Program> {
    let job = job(order)?;
    let ((from_us, input), (output, to_us), (errors, errors_to_us)) = (io::pipe()?, io::pipe()?, io::pipe()?);
    let given: [HANDLE; 3] = [from_us.as_raw_handle(), to_us.as_raw_handle(), errors_to_us.as_raw_handle()];
    let jobs = [job.as_raw_handle()];
    let alone = ONLY_THIS_PROCESS;
    let capabilities = SECURITY_CAPABILITIES { AppContainerSid: sid.map_or(null_mut(), |s| s.0), Capabilities: null_mut(), CapabilityCount: 0, Reserved: 0 };
    let mut attributes: Vec<(u32, *const c_void, usize)> = vec![
        (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, given.as_ptr().cast(), size_of_val(&given)),
        (PROC_THREAD_ATTRIBUTE_JOB_LIST, jobs.as_ptr().cast(), size_of_val(&jobs)),
        (PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, (&raw const alone).cast(), size_of_val(&alone)),
    ];
    if sid.is_some() {
        attributes.push((PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, (&raw const capabilities).cast(), size_of_val(&capabilities)));
    }
    let (program, folder) = (wide(plain(&order.program)), wide(plain(&order.folder)));
    let mut line: Vec<u16> = [u16::from(b'"')].into_iter().chain(plain(&order.program).encode_wide()).chain([u16::from(b'"'), 0]).collect();
    let mut info = PROCESS_INFORMATION::default();
    // SAFETY: everything given lives until the end of the calls; the list is deleted
    unsafe {
        for h in given {
            if SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                return Err(last("pipe"));
            }
        }
        let mut size = 0;
        InitializeProcThreadAttributeList(null_mut(), attributes.len() as u32, 0, &mut size);
        let mut list = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = list.as_mut_ptr().cast();
        if InitializeProcThreadAttributeList(list, attributes.len() as u32, 0, &mut size) == 0 {
            return Err(last("attributes"));
        }
        let mut done = Ok(());
        for (what, value, size) in attributes {
            if done.is_ok() && UpdateProcThreadAttribute(list, 0, what as usize, value, size, null_mut(), null()) == 0 {
                done = Err(last(&format!("attribute {what:x}")));
            }
        }
        let mut how = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
        how.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        how.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        [how.StartupInfo.hStdInput, how.StartupInfo.hStdOutput, how.StartupInfo.hStdError] = given;
        let flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | DETACHED_PROCESS | BELOW_NORMAL_PRIORITY_CLASS;
        if done.is_ok() && CreateProcessW(program.as_ptr(), line.as_mut_ptr(), null(), null(), 1, flags, environment.as_ptr().cast(), folder.as_ptr(), (&raw const how).cast(), &mut info) == 0 {
            done = Err(last("CreateProcess"));
        }
        DeleteProcThreadAttributeList(list);
        done?;
        drop(OwnedHandle::from_raw_handle(info.hThread));
        Ok(Program { input: Some(Box::new(input)), output: Some(Box::new(output)), errors: Some(Box::new(errors)), process: Process { handle: OwnedHandle::from_raw_handle(info.hProcess), killed: false, _job: job } })
    }
}
