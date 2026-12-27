//! The four things DCMM has to ask Windows itself for, because Rust's library
//! has no way to: starting a copy of DCMM with an administrator's rights, a
//! ping, locking a secret away so that only this Windows account can read it,
//! and a plain message when DCMM has no window of its own. This is the only
//! file with `unsafe` in it.

use std::ffi::OsStr;
use std::io;
use std::net::Ipv4Addr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::null;
use std::time::Duration;
use windows_sys::Win32::Foundation::{LocalFree, WAIT_OBJECT_0};
use windows_sys::Win32::NetworkManagement::IpHelper::{IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY};
use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONERROR, MB_SETFOREGROUND, MB_YESNO, SW_HIDE};

/// What Windows answers when the player says No to its question.
pub const SAID_NO: i32 = 1223;

/// Zero-ended text, as Windows wants it.
fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// A message with "Yes" and "No", for when DCMM's window cannot be had. Waits
/// for the answer.
pub fn ask(title: &str, text: &str) -> bool {
    let (title, text) = (wide(title.as_ref()), wide(text.as_ref()));
    // SAFETY: both texts end with a zero and live until the call returns. No
    // window owns the message, which the call allows.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONERROR | MB_SETFOREGROUND) == IDYES }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_pc_answers_and_a_place_that_is_nowhere_does_not() {
        assert!(ping(Ipv4Addr::LOCALHOST, Duration::from_secs(2)).is_some());
        assert_eq!(ping(Ipv4Addr::new(192, 0, 2, 1), Duration::from_millis(300)), None);
    }
}
