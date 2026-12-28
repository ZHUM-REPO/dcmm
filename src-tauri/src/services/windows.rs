//! The six things DCMM has to ask Windows itself for, because Rust's library
//! has no way to: starting a copy of DCMM with an administrator's rights, and
//! whether this one has them, a ping, locking a secret away so that only this
//! Windows account can read it, a plain message when DCMM has no window of its
//! own, and word of the web view when a part of it crashes. This is the only
//! file with `unsafe` in it.

use crate::services::page::Gone;
use std::ffi::OsStr;
use std::io;
use std::net::Ipv4Addr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::null;
use std::time::Duration;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, ProcessFailedEventHandler};
use windows::core::{Interface as _, PWSTR};
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::NetworkManagement::IpHelper::{IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY};
use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevationType, TokenElevationTypeFull, TOKEN_ELEVATION_TYPE, TOKEN_QUERY};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetExitCodeProcess, OpenMutexW, OpenProcess, OpenProcessToken, TerminateProcess, WaitForSingleObject, PROCESS_TERMINATE, SYNCHRONIZATION_SYNCHRONIZE};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetSystemMetrics, GetWindowThreadProcessId, MessageBoxW, SendMessageTimeoutW, IDYES, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_YESNO, SMTO_NORMAL, SM_SHUTTINGDOWN, SW_HIDE, WM_NULL,
};

/// What Windows answers when the player says No to its question.
pub const SAID_NO: i32 = 1223;

/// Zero-ended text, as Windows wants it.
fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Whether somebody started DCMM as an administrator, beside programs that
/// run without those rights. No, where Windows' questions about them are
/// switched off: there every program has them.
pub fn is_elevated() -> bool {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the process's own handle needs no closing, and `token` is
    // written when the call succeeds.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        log::debug!("whether DCMM has an administrator's rights is not known: {}", io::Error::last_os_error());
        return false;
    }
    // SAFETY: the handle is DCMM's, and nothing else closes it.
    let token = unsafe { OwnedHandle::from_raw_handle(token as _) };
    let mut kind: TOKEN_ELEVATION_TYPE = 0;
    let mut written = 0;
    // SAFETY: the place to write to is as long as is said.
    let known = unsafe { GetTokenInformation(token.as_raw_handle() as _, TokenElevationType, (&raw mut kind).cast(), size_of::<TOKEN_ELEVATION_TYPE>() as u32, &mut written) };
    known != 0 && kind == TokenElevationTypeFull
}

/// The DCMM that was started before this one, as it can be seen from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum First {
    /// None is there, or one that lets nobody near it (`services::alone`).
    None,
    /// It is ending, or has only just begun.
    Fleeting,
    /// It takes over what another start brings.
    Open,
    /// It is there and does not answer. The number of its process.
    Stuck(u32),
}

/// Looks for the DCMM that was started first. `patience` is for its answer.
/// The names are those of the plugin that hands a second start over to it.
pub fn the_first(identifier: &str, patience: Duration) -> First {
    let [name, class, window] = ["sim", "sic", "siw"].map(|end| wide(format!("{identifier}-{end}").as_ref()));
    let (mut answer, mut process) = (0, 0);
    // SAFETY: the names end with a zero and live until the end of this
    // function. The handle is closed at once, and only if there is one. The
    // message carries nothing, and both answers have their place.
    unsafe {
        let there = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        if there.is_null() {
            return First::None;
        }
        CloseHandle(there);
        let takes = FindWindowW(class.as_ptr(), window.as_ptr());
        if takes.is_null() {
            return First::Fleeting;
        }
        if SendMessageTimeoutW(takes, WM_NULL, 0, 0, SMTO_NORMAL, patience.as_millis() as u32, &mut answer) != 0 {
            return First::Open;
        }
        GetWindowThreadProcessId(takes, &mut process);
    }
    // It can have closed its window meanwhile.
    if process == 0 { First::Fleeting } else { First::Stuck(process) }
}

/// Ends a program from outside, as the Task Manager does.
pub fn end(process: u32) -> io::Result<()> {
    // SAFETY: the handle is DCMM's own and closed by `OwnedHandle`, and only
    // used when there is one.
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, process);
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let handle = OwnedHandle::from_raw_handle(handle as _);
        if TerminateProcess(handle.as_raw_handle() as _, 1) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// A message with "Yes" and "No", for when DCMM's window cannot be had. Waits
/// for the answer.
pub fn ask(title: &str, text: &str) -> bool {
    let (title, text) = (wide(title.as_ref()), wide(text.as_ref()));
    // SAFETY: both texts end with a zero and live until the call returns. No
    // window owns the message, which the call allows.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONERROR | MB_SETFOREGROUND) == IDYES }
}

/// A message with "OK", as above.
pub fn tell(title: &str, text: &str) {
    let (title, text) = (wide(title.as_ref()), wide(text.as_ref()));
    // SAFETY: as above.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND) };
}

/// Starts `program` with an administrator's rights, which makes Windows ask
/// the player, and waits for its end. Gives its exit code. `args` is one line,
/// quoted by the caller. The question comes up in front of `window`.
///
/// Blocks for as long as the question is open; call it on a thread of its own.
pub fn run_as_admin(program: &Path, args: &str, window: isize, patience: Duration) -> io::Result<u32> {
    let (verb, file, args) = (wide("runas".as_ref()), wide(program.as_os_str()), wide(args.as_ref()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: window as _,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SAFETY: `info` has the right size and is otherwise zero, which the call
    // reads as "not given". Its texts end with a zero and live until the end
    // of this function. The process handle it gives (asked for by the first
    // flag) belongs to us and is closed by `OwnedHandle`. COM is set up for
    // this thread as the documentation of the call advises, and taken down
    // only if that worked.
    let process = unsafe {
        let com = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let started = ShellExecuteExW(&mut info) != 0;
        let error = io::Error::last_os_error();
        if com >= 0 {
            CoUninitialize();
        }
        if !started {
            return Err(error);
        }
        if info.hProcess.is_null() {
            return Err(io::Error::other("Windows started no process"));
        }
        OwnedHandle::from_raw_handle(info.hProcess as _)
    };
    let millis = u32::try_from(patience.as_millis()).unwrap_or(u32::MAX - 1);
    let mut code = 0;
    // SAFETY: the handle is open until `process` is dropped, and `code` is a
    // place for the answer.
    unsafe {
        if WaitForSingleObject(process.as_raw_handle() as _, millis) != WAIT_OBJECT_0 {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "it did not come to an end"));
        }
        if GetExitCodeProcess(process.as_raw_handle() as _, &mut code) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(code)
}

/// Locks a secret (`true`) or opens it again. Windows does it with a key of
/// the account that is signed in: a copy of the file is of no use elsewhere.
pub fn lock_away(secret: &[u8], lock: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: u32::try_from(secret.len()).map_err(io::Error::other)?, pbData: secret.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: `input` describes `secret`, which both calls only read, and it
    // lives until they return. `output` is filled by them with memory of
    // Windows' own, which is copied and then given back with `LocalFree`, as
    // the documentation of both says. All other parameters may be null.
    unsafe {
        let call = if lock { CryptProtectData(&input, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output) } else { CryptUnprotectData(&input, std::ptr::null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output) };
        if call == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = if output.pbData.is_null() { Vec::new() } else { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

/// How long an answer to a ping takes, in milliseconds. `None`: no answer.
/// Needs no special rights, unlike a ping of one's own making.
pub fn ping(ip: Ipv4Addr, patience: Duration) -> Option<u32> {
    let data = *b"DCMM ping";
    // Room for the answer, what was sent, and 8 bytes for an error message, as
    // the documentation asks; `u64` so that it lies where a pointer may lie.
    let mut answer = vec![0u64; (size_of::<ICMP_ECHO_REPLY>() + data.len() + 8).div_ceil(8) + 1];
    let room = (answer.len() * 8) as u32;
    // SAFETY: the handle is checked, used here only and closed; both buffers
    // are as long as said and live through the call, which waits for the end.
    // An answer is read only if the call says that there is one, from the
    // start of a buffer that is big enough and aligned for it.
    unsafe {
        let handle = IcmpCreateFile();
        if handle.is_null() || handle as isize == -1 {
            log::warn!("ping: Windows gives no handle: {}", io::Error::last_os_error());
            return None;
        }
        let answers = IcmpSendEcho(handle, u32::from_ne_bytes(ip.octets()), data.as_ptr() as _, data.len() as u16, null(), answer.as_mut_ptr() as _, room, patience.as_millis() as u32);
        IcmpCloseHandle(handle);
        let first = &*(answer.as_ptr() as *const ICMP_ECHO_REPLY);
        (answers > 0 && first.Status == 0).then_some(first.RoundTripTime)
    }
}

/// Calls `heard` when a process of the web view ends by itself, with a few
/// words for the log. Not while Windows shuts down, which ends them all.
///
/// Has to be called on the thread of the window; `with_webview` does that.
pub fn on_view_failed(view: &ICoreWebView2Controller, heard: impl Fn(Gone, &str) + 'static) -> windows::core::Result<()> {
    let listener = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        // SAFETY: takes a number and gives a number.
        let shutting_down = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
        if let Some(args) = args {
            let (gone, why) = what_failed(&args);
            if shutting_down {
                log::info!("Windows shuts down: {why}");
            } else {
                heard(gone, &why);
            }
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: both objects are alive, and the web view keeps the listener. The
    // token would only be needed to stop listening before the window is gone.
    unsafe { view.CoreWebView2()?.add_ProcessFailed(&listener, &mut token) }
}

/// Which part of the web view ended, and why.
fn what_failed(args: &ICoreWebView2ProcessFailedEventArgs) -> (Gone, String) {
    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
    let mut reason = COREWEBVIEW2_PROCESS_FAILED_REASON_UNEXPECTED;
    let (mut code, mut name) = (0, PWSTR::null());
    // SAFETY: each call writes one value into the place it is given. The name
    // belongs to us then, and `take_pwstr` frees it. An older web view that
    // cannot tell more than the kind says so when it is asked for the rest.
    let name = unsafe {
        let mut told = args.ProcessFailedKind(&mut kind);
        if let Ok(more) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
            told = told.and(more.Reason(&mut reason)).and(more.ExitCode(&mut code)).and(more.ProcessDescription(&mut name));
        }
        if let Err(e) = told {
            log::debug!("the web view does not say everything about it: {e}");
        }
        take_pwstr(name)
    };
    let gone = match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Gone::View,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Gone::Page,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => Gone::Hangs,
        _ => Gone::Helper,
    };
    let part = match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "the web view",
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => "its process",
        COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => "the process of a page inside the page",
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => "the process for the graphics card",
        _ if name.is_empty() => "a helper",
        _ => name.as_str(),
    };
    let how = match reason {
        COREWEBVIEW2_PROCESS_FAILED_REASON_UNRESPONSIVE => "does not answer",
        COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED => "was ended from outside",
        COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED => "crashed",
        COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED => "could not be started",
        COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY => "found no more memory",
        COREWEBVIEW2_PROCESS_FAILED_REASON_PROFILE_DELETED => "lost its folder",
        _ => "ended unexpectedly",
    };
    (gone, format!("{part} {how} (code {code:#x})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dcmm_that_is_not_there_is_not_found() {
        assert_eq!(the_first("com.example.never-started", Duration::from_millis(50)), First::None);
        assert!(end(u32::MAX).is_err());
    }

    #[test]
    fn this_pc_answers_and_a_place_that_is_nowhere_does_not() {
        assert!(ping(Ipv4Addr::LOCALHOST, Duration::from_secs(2)).is_some());
        assert_eq!(ping(Ipv4Addr::new(192, 0, 2, 1), Duration::from_millis(300)), None);
    }
}
