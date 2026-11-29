//! Finding the devices: they announce themselves as `_bangolufsen._tcp` (Bonjour). The
//! looking itself is the plug-in kit's (one copy for every plug-in); here a found service
//! becomes a B&O device, by the serial number in its TXT record.

use ctnext_plugin_kit::mdns as kit;

const SERVICE: &str = "_bangolufsen._tcp";

/// A device found on the network.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The serial number (stays the same when the name or address changes).
    pub serial: String,
    /// Its own name, as set in the B&O app.
    pub name: String,
    pub host: String,
    pub port: u16,
}

/// A found service as a device: "sn" is the serial number, "fn" the name the person gave
/// it (else from the Bonjour name, "…-12345678").
fn device(f: &kit::Found) -> Found {
    let serial = kit::txt_value(&f.txt, "sn").unwrap_or_else(|| f.name.rsplit('-').next().unwrap_or(&f.name).to_string());
    let name = kit::txt_value(&f.txt, "fn").unwrap_or_else(|| f.name.clone());
    Found { serial, name, host: f.host.clone(), port: f.port }
}

/// Keeps looking for devices for as long as the plug-in runs; `changed` gets the whole
/// list each time it changes (one entry per device, also when it has two names).
pub fn browse(changed: impl Fn(Vec<Found>)) {
    kit::browse(SERVICE, move |services| {
        let mut list: Vec<Found> = Vec::new();
        for f in services.iter().map(device) {
            if !list.iter().any(|x| x.serial == f.serial) {
                list.push(f);
            }
        }
        changed(list);
    });
}

#[cfg(test)]
mod tests {
    /// The serial number and own name come from the TXT record; without them, from the
    /// Bonjour name.
    #[test]
    fn a_service_becomes_a_device() {
        let mut txt = Vec::new();
        for item in ["fn=Beovision Theatre", "sn=12345678"] {
            txt.push(item.len() as u8);
            txt.extend_from_slice(item.as_bytes());
        }
        let f = ctnext_plugin_kit::mdns::Found { name: "Beovision-Theatre-12345678".into(), host: "theatre.local".into(), port: 80, txt };
        let d = super::device(&f);
        assert_eq!((d.serial.as_str(), d.name.as_str()), ("12345678", "Beovision Theatre"));
        let bare = ctnext_plugin_kit::mdns::Found { txt: Vec::new(), ..f };
        assert_eq!(super::device(&bare).serial, "12345678");
    }
}
