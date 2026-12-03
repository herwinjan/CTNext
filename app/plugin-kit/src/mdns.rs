//! Finding servers and devices: they announce themselves with Bonjour (e.g.
//! `_home-assistant._tcp`). Uses macOS's own Bonjour service (dns_sd in libSystem),
//! which is what CTnext's sandbox allows (no network listening of our own).
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

use std::ffi::{CStr, CString, c_char, c_void};
use std::time::{Duration, Instant};

/// A service found on the network.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Its Bonjour name.
    pub name: String,
    pub host: String,
    pub port: u16,
    /// Its TXT record (see `txt_value`).
    pub txt: Vec<u8>,
}

type Ref = *mut c_void;
type BrowseReply = extern "C" fn(Ref, u32, u32, i32, *const c_char, *const c_char, *const c_char, *mut c_void);
type ResolveReply = extern "C" fn(Ref, u32, u32, i32, *const c_char, *const c_char, u16, u16, *const u8, *mut c_void);

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn DNSServiceBrowse(sd: *mut Ref, flags: u32, iface: u32, regtype: *const c_char, domain: *const c_char, cb: BrowseReply, ctx: *mut c_void) -> i32;
    fn DNSServiceResolve(
        sd: *mut Ref,
        flags: u32,
        iface: u32,
        name: *const c_char,
        regtype: *const c_char,
        domain: *const c_char,
        cb: ResolveReply,
        ctx: *mut c_void,
    ) -> i32;
    fn DNSServiceRefSockFD(sd: Ref) -> i32;
    fn DNSServiceProcessResult(sd: Ref) -> i32;
    fn DNSServiceRefDeallocate(sd: Ref);
    fn poll(fds: *mut PollFd, n: u32, timeout: i32) -> i32;
}

const FLAG_ADD: u32 = 0x2;

/// What the browse callback heard: (added, name, domain, interface).
type Heard = Vec<(bool, String, String, u32)>;

extern "C" fn on_browse(_: Ref, flags: u32, iface: u32, err: i32, name: *const c_char, _: *const c_char, domain: *const c_char, ctx: *mut c_void) {
    if err != 0 || name.is_null() || domain.is_null() || ctx.is_null() {
        return;
    }
    // SAFETY: ctx is the `Heard` that `browse` passed in and keeps alive while it
    // processes results; the strings are valid for the duration of the callback.
    let heard = unsafe { &mut *(ctx as *mut Heard) };
    // SAFETY: DNS-SD passes NUL-terminated strings (and a TXT buffer of txt_len bytes) that stay valid for the whole callback; they are copied out at once.
    let (name, domain) = unsafe { (CStr::from_ptr(name).to_string_lossy().to_string(), CStr::from_ptr(domain).to_string_lossy().to_string()) };
    heard.push((flags & FLAG_ADD != 0, name, domain, iface));
}

/// What resolving gave: host, port, TXT record.
type Resolved = Option<(String, u16, Vec<u8>)>;

extern "C" fn on_resolve(_: Ref, _: u32, _: u32, err: i32, _: *const c_char, host: *const c_char, port: u16, txt_len: u16, txt: *const u8, ctx: *mut c_void) {
    if err != 0 || host.is_null() || ctx.is_null() {
        return;
    }
    // SAFETY: ctx is the `Resolved` that `resolve` passed in; host and txt are valid
    // for the duration of the callback (txt for txt_len bytes).
    let out = unsafe { &mut *(ctx as *mut Resolved) };
    // SAFETY: DNS-SD passes NUL-terminated strings (and a TXT buffer of txt_len bytes) that stay valid for the whole callback; they are copied out at once.
    let host = unsafe { CStr::from_ptr(host).to_string_lossy().to_string() };
    // SAFETY: DNS-SD passes NUL-terminated strings (and a TXT buffer of txt_len bytes) that stay valid for the whole callback; they are copied out at once.
    let txt = if txt.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(txt, txt_len as usize).to_vec() } };
    *out = Some((host, u16::from_be(port), txt));
}

/// What waiting on the service's socket gave.
enum Wait {
    /// An answer, handled.
    Answer,
    /// Nothing within the limit.
    Quiet,
    /// The connection to Bonjour is gone (it restarted, say): start a new one. Treating
    /// this as "quiet" would spin: the socket keeps saying "ready" and nothing can be read.
    Broken,
}

/// Waits for an answer on the service's socket (at most `limit`).
fn wait_and_process(sd: Ref, limit: Duration) -> Wait {
    // SAFETY: sd is a live DNSServiceRef owned by the caller.
    let fd = unsafe { DNSServiceRefSockFD(sd) };
    if fd < 0 {
        return Wait::Broken;
    }
    let mut p = PollFd { fd, events: 1, revents: 0 };
    let ms = limit.as_millis().min(i32::MAX as u128) as i32;
    // SAFETY: one valid pollfd.
    let ready = unsafe { poll(&mut p, 1, ms) };
    match ready {
        0 => Wait::Quiet,
        r if r < 0 => {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                Wait::Quiet
            } else {
                Wait::Broken
            }
        }
        _ => {
            // SAFETY: there is data on the socket, so this does not block.
            if unsafe { DNSServiceProcessResult(sd) } == 0 { Wait::Answer } else { Wait::Broken }
        }
    }
}

/// The key=value pairs of a TXT record.
pub fn txt_value(txt: &[u8], key: &str) -> Option<String> {
    let mut i = 0;
    while i < txt.len() {
        let n = txt[i] as usize;
        let item = txt.get(i + 1..i + 1 + n)?;
        let text = String::from_utf8_lossy(item);
        if let Some((k, v)) = text.split_once('=')
            && k.eq_ignore_ascii_case(key)
        {
            return Some(v.to_string());
        }
        i += 1 + n;
    }
    None
}

fn resolve(service: &str, name: &str, domain: &str, iface: u32) -> Option<Found> {
    let (name_c, type_c, domain_c) = (CString::new(name).ok()?, CString::new(service).ok()?, CString::new(domain).ok()?);
    let mut out: Resolved = None;
    let mut sd: Ref = std::ptr::null_mut();
    // SAFETY: valid C strings and an out pointer; `out` outlives the ref (deallocated below).
    let err = unsafe {
        DNSServiceResolve(&mut sd, 0, iface, name_c.as_ptr(), type_c.as_ptr(), domain_c.as_ptr(), on_resolve, &mut out as *mut Resolved as *mut c_void)
    };
    if err != 0 || sd.is_null() {
        return None;
    }
    let until = Instant::now() + Duration::from_secs(3);
    while out.is_none() && Instant::now() < until {
        if let Wait::Broken = wait_and_process(sd, until.saturating_duration_since(Instant::now())) {
            break;
        }
    }
    // SAFETY: created above, not used after this.
    unsafe { DNSServiceRefDeallocate(sd) };
    let (host, port, txt) = out?;
    Some(Found { name: name.to_string(), host, port, txt })
}

/// Keeps looking for `service` (e.g. "_home-assistant._tcp") for as long as the plug-in
/// runs; `changed` gets the whole list each time it changes.
pub fn browse(service: &str, changed: impl Fn(Vec<Found>)) {
    let Ok(type_c) = CString::new(service) else { return };
    loop {
        let mut heard: Heard = Vec::new();
        let mut sd: Ref = std::ptr::null_mut();
        // SAFETY: valid arguments; `heard` stays alive (and in place) while `sd` lives.
        let err = unsafe { DNSServiceBrowse(&mut sd, 0, 0, type_c.as_ptr(), std::ptr::null(), on_browse, &mut heard as *mut Heard as *mut c_void) };
        if err != 0 || sd.is_null() {
            std::thread::sleep(Duration::from_secs(10));
            continue;
        }
        // name -> found (one service can show on several network interfaces)
        // (name, network interface, found): a service seen on Wi-Fi and Ethernet is there
        // until the last of them goes
        let mut known: Vec<(String, u32, Found)> = Vec::new();
        let mut failed = 0;
        loop {
            match wait_and_process(sd, Duration::from_secs(5)) {
                Wait::Answer => {}
                Wait::Quiet => continue,
                Wait::Broken => break,
            }
            let news: Heard = std::mem::take(&mut heard);
            let mut any = false;
            for (added, name, domain, iface) in news {
                if added {
                    if known.iter().any(|(n, i, _)| *n == name && *i == iface) {
                        continue;
                    }
                    // on another network as well: the same service, no need to ask again
                    if let Some(f) = known.iter().find(|(n, _, _)| *n == name).map(|(_, _, f)| f.clone()) {
                        known.push((name, iface, f));
                        continue;
                    }
                    match resolve(service, &name, &domain, iface) {
                        Some(f) => {
                            known.push((name, iface, f));
                            any = true;
                        }
                        None => failed += 1,
                    }
                } else {
                    let had = known.iter().any(|(n, _, _)| *n == name);
                    known.retain(|(n, i, _)| !(*n == name && *i == iface));
                    any |= had && !known.iter().any(|(n, _, _)| *n == name);
                }
            }
            if any {
                let mut list: Vec<Found> = Vec::new();
                for (name, _, f) in &known {
                    if !list.iter().any(|x| x.name == *name) {
                        list.push(f.clone());
                    }
                }
                list.sort_by_key(|a| a.name.to_lowercase());
                changed(list);
            }
            if failed > 50 {
                break;
            }
        }
        // SAFETY: created above, not used after this.
        unsafe { DNSServiceRefDeallocate(sd) };
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_devices_txt_record_values_are_read() {
        let mut txt = Vec::new();
        for item in ["fn=Beovision Theatre", "sn=12345678", "bu=/api/v1/"] {
            txt.push(item.len() as u8);
            txt.extend_from_slice(item.as_bytes());
        }
        assert_eq!(super::txt_value(&txt, "fn").as_deref(), Some("Beovision Theatre"));
        assert_eq!(super::txt_value(&txt, "SN").as_deref(), Some("12345678"));
        assert_eq!(super::txt_value(&txt, "xx"), None);
        // a record that lies about its length
        assert_eq!(super::txt_value(&[40, b'a'], "a"), None);
    }
}
