//! Secrets (a plug-in's access tokens) in the macOS keychain, never in the settings file.
//!
//! Each is a generic password of the service "CTnext" with an account such as
//! "plugin/home-assistant/c1a2/token". The keychain lets only CTnext (as signed) read them
//! without asking.
#![allow(unsafe_code)] // see AGENTS.md: system calls (AppKit, CoreGraphics, keychain, sandbox, DNS-SD)

const SERVICE: &str = "CTnext";

/// The account name of a plug-in connection's secret field.
pub fn account(plugin: &str, connection: &str, field: &str) -> String {
    format!("plugin/{plugin}/{connection}/{field}")
}

mod mac {
    use std::ffi::c_void;
    use std::os::raw::c_char;

    type OSStatus = i32;
    type ItemRef = *mut c_void;
    const NOT_FOUND: OSStatus = -25300;

    // SAFETY: these are the Security framework's keychain functions with their C
    // signatures (SecKeychain.h, SecKeychainItem.h); every call below passes lengths that
    // match its buffers and frees what the framework hands out.
    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecKeychainFindGenericPassword(
            keychain: *const c_void,
            service_len: u32,
            service: *const c_char,
            account_len: u32,
            account: *const c_char,
            password_len: *mut u32,
            password: *mut *mut c_void,
            item: *mut ItemRef,
        ) -> OSStatus;
        fn SecKeychainAddGenericPassword(
            keychain: *const c_void,
            service_len: u32,
            service: *const c_char,
            account_len: u32,
            account: *const c_char,
            password_len: u32,
            password: *const c_void,
            item: *mut ItemRef,
        ) -> OSStatus;
        fn SecKeychainItemModifyAttributesAndData(item: ItemRef, attrs: *const c_void, len: u32, data: *const c_void) -> OSStatus;
        fn SecKeychainItemDelete(item: ItemRef) -> OSStatus;
        fn SecKeychainItemFreeContent(attrs: *const c_void, data: *mut c_void) -> OSStatus;
    }
    // SAFETY: CFRelease as CoreFoundation declares it; called once per object we own.
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    fn len(s: &str) -> Result<u32, String> {
        u32::try_from(s.len()).map_err(|_| "too long".to_string())
    }

    /// The item and (when asked) its secret; None when there is none.
    fn find(service: &str, account: &str, want_secret: bool) -> Result<Option<(ItemRef, Option<String>)>, String> {
        let (mut plen, mut pdata, mut item): (u32, *mut c_void, ItemRef) = (0, std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: lengths and pointers of live &str; out-pointers to locals; the data is
        // copied and freed with the keychain's own function.
        let status = unsafe {
            SecKeychainFindGenericPassword(
                std::ptr::null(),
                len(service)?,
                service.as_ptr().cast(),
                len(account)?,
                account.as_ptr().cast(),
                if want_secret { &mut plen } else { std::ptr::null_mut() },
                if want_secret { &mut pdata } else { std::ptr::null_mut() },
                &mut item,
            )
        };
        if status == NOT_FOUND {
            return Ok(None);
        }
        if status != 0 {
            return Err(format!("keychain error {status}"));
        }
        let secret = if want_secret && !pdata.is_null() {
            // SAFETY: the keychain gave `plen` bytes at `pdata`.
            let bytes = unsafe { std::slice::from_raw_parts(pdata as *const u8, plen as usize) }.to_vec();
            // SAFETY: pdata was returned by SecKeychainFindGenericPassword above and is freed exactly once, after its bytes were copied.
            unsafe {
                SecKeychainItemFreeContent(std::ptr::null(), pdata);
            }
            Some(String::from_utf8_lossy(&bytes).to_string())
        } else {
            None
        };
        Ok(Some((item, secret)))
    }

    fn release(item: ItemRef) {
        if !item.is_null() {
            // SAFETY: an item the keychain gave us, released once.
            unsafe { CFRelease(item) }
        }
    }

    pub fn get(service: &str, account: &str) -> Result<Option<String>, String> {
        Ok(find(service, account, true)?.map(|(item, secret)| {
            release(item);
            secret.unwrap_or_default()
        }))
    }

    pub fn set(service: &str, account: &str, secret: &str) -> Result<(), String> {
        let status = match find(service, account, false)? {
            Some((item, _)) => {
                // SAFETY: a live item and the bytes of a live &str.
                let s = unsafe { SecKeychainItemModifyAttributesAndData(item, std::ptr::null(), len(secret)?, secret.as_ptr().cast()) };
                release(item);
                s
            }
            // SAFETY: lengths and pointers of live &str; no item asked back.
            None => unsafe {
                SecKeychainAddGenericPassword(
                    std::ptr::null(),
                    len(service)?,
                    service.as_ptr().cast(),
                    len(account)?,
                    account.as_ptr().cast(),
                    len(secret)?,
                    secret.as_ptr().cast(),
                    std::ptr::null_mut(),
                )
            },
        };
        if status == 0 { Ok(()) } else { Err(format!("keychain error {status}")) }
    }

    pub fn delete(service: &str, account: &str) -> Result<(), String> {
        let Some((item, _)) = find(service, account, false)? else { return Ok(()) };
        // SAFETY: a live item, deleted and then released once.
        let status = unsafe { SecKeychainItemDelete(item) };
        release(item);
        if status == 0 { Ok(()) } else { Err(format!("keychain error {status}")) }
    }
}

/// The secret of `account`, if there is one.
pub fn get(account: &str) -> Option<String> {
    mac::get(SERVICE, account).unwrap_or_else(|e| {
        crate::util::logfile::write(&format!("keychain: {account}: {e}"));
        None
    })
}

/// Stores (or replaces) a secret.
pub fn set(account: &str, secret: &str) -> Result<(), String> {
    mac::set(SERVICE, account, secret)
}

/// Removes a secret (none there: fine).
pub fn delete(account: &str) -> Result<(), String> {
    mac::delete(SERVICE, account)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    /// Writes, replaces, reads and removes an item in the login keychain (a test item
    /// of its own service): run by hand with `--ignored`.
    #[test]
    #[ignore = "uses the real keychain (macOS may ask for permission); run by hand: cargo test -- --ignored"]
    fn the_keychain_keeps_a_secret() {
        let (svc, acct) = ("CTnext test", "plugin/test/c1/token");
        let _ = super::mac::delete(svc, acct);
        assert_eq!(super::mac::get(svc, acct).unwrap(), None);
        super::mac::set(svc, acct, "first").unwrap();
        assert_eq!(super::mac::get(svc, acct).unwrap().as_deref(), Some("first"));
        super::mac::set(svc, acct, "sëcond").unwrap();
        assert_eq!(super::mac::get(svc, acct).unwrap().as_deref(), Some("sëcond"));
        super::mac::delete(svc, acct).unwrap();
        assert_eq!(super::mac::get(svc, acct).unwrap(), None);
    }
}
