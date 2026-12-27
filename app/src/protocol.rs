//! Wire protocol for the CT-style control console.
//!
//! The console shows up as a USB serial port (CDC ACM). After an HTTP-style
//! "upgrade" handshake, both sides exchange WebSocket-like binary frames:
//!   * host -> device: `0x82, 0x80 + len, 0,0,0,0` then the payload
//!     (payloads longer than 255 bytes use a 14-byte extended header)
//!   * device -> host: `0x82, len` then the payload
//!
//! Every payload is `[length, command, transaction id, data...]`.

pub const VENDOR_ID: u16 = 0x2ec2;
/// The Loupedeck Live as sold under another name (the Razer Stream Controller).
const RAZER_VENDOR_ID: u16 = 0x1532;
const RAZER_LIVE: u16 = 0x0d06;
const LIVE: u16 = 0x0004;
/// The later CT (its back says V3.00). Its keys and strips are one screen: it confirms
/// pictures for the three separate screens of the earlier CT and shows none of them.
const CT_ONE_SCREEN: u16 = 0x0007;

/// Does this USB device only know the one large screen (`DISPLAY_MAIN`)?
pub fn one_screen_only(vendor: u16, product: u16) -> bool {
    Model::from_usb(vendor, product) == Some(Model::Live) || (vendor, product) == (VENDOR_ID, CT_ONE_SCREEN)
}

/// Which console. They speak the same protocol, with the same numbers for the knobs and
/// the round buttons; the Live is the top half of the CT: no wheel, no square buttons,
/// and always one screen (`DISPLAY_MAIN`).
///
/// The Live part is built from public descriptions of the device, not tried on one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    #[default]
    Ct,
    Live,
}

impl Model {
    /// The console a USB device is, by its maker and product numbers; None: not a console.
    /// Any other product of the maker counts as a CT, as before there were models.
    pub fn from_usb(vendor: u16, product: u16) -> Option<Model> {
        match (vendor, product) {
            (VENDOR_ID, LIVE) | (RAZER_VENDOR_ID, RAZER_LIVE) => Some(Model::Live),
            (VENDOR_ID, _) => Some(Model::Ct),
            _ => None,
        }
    }

    /// The big wheel with its screen, and the twelve square buttons: the CT's lower half.
    pub fn has_lower_half(self) -> bool {
        self == Model::Ct
    }

    /// Does this console have that control?
    pub fn has(self, c: Control) -> bool {
        self.has_lower_half() || !matches!(c, Control::Wheel | Control::Square(_))
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::Ct => "Loupedeck CT",
            Model::Live => "Loupedeck Live",
        }
    }
}

pub const UPGRADE_REQUEST: &[u8] = b"GET /index.html\nHTTP/1.1\nConnection: Upgrade\nUpgrade: websocket\nSec-WebSocket-Key: 123abc\n\n";
pub const CLOSE_FRAME: [u8; 6] = [0x88, 0x80, 0x00, 0x00, 0x00, 0x00];

pub mod cmd {
    pub const BUTTON: u8 = 0x00;
    pub const KNOB: u8 = 0x01;
    pub const SET_COLOR: u8 = 0x02;
    pub const SERIAL: u8 = 0x03;
    /// Part of the console's protocol; CTnext doesn't send it (yet).
    #[allow(dead_code)]
    pub const RESET: u8 = 0x06;
    pub const VERSION: u8 = 0x07;
    pub const BRIGHTNESS: u8 = 0x09;
    pub const DRAW: u8 = 0x0f;
    pub const FRAMEBUFFER: u8 = 0x10;
    pub const VIBRATE: u8 = 0x1b;
    pub const TOUCH: u8 = 0x4d;
    pub const TOUCH_WHEEL: u8 = 0x52;
    pub const TOUCH_END: u8 = 0x6d;
    pub const TOUCH_END_WHEEL: u8 = 0x72;
}

/// Every physical control on the console that reports presses or turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum Control {
    /// Large wheel in the middle.
    Wheel,
    /// Six side knobs: 0..3 left (top..bottom), 3..6 right (top..bottom).
    Knob(u8),
    /// Eight round buttons with colour LEDs, 0..8 left to right.
    Round(u8),
    /// Twelve square buttons, see [`SQUARE_NAMES`].
    Square(u8),
    /// Twelve touch keys on the main screen, 0..12 row by row.
    Key(u8),
    /// Anything we do not recognise yet (raw id).
    Unknown(u8),
}

/// Square buttons in the order of [`Control::Square`]:
/// left block (2 wide, 3 high) then right block.
pub const SQUARE_NAMES: [&str; 12] = ["Home", "Enter", "Undo", "Save", "Keyboard", "Fn left", "A", "B", "C", "D", "Fn right", "E"];
/// Device ids of the square buttons, same order as [`SQUARE_NAMES`].
const SQUARE_IDS: [u8; 12] = [0x0f, 0x12, 0x10, 0x13, 0x11, 0x14, 0x15, 0x18, 0x16, 0x19, 0x17, 0x1a];

impl Control {
    pub fn from_button_id(id: u8) -> Control {
        match id {
            0x00 => Control::Wheel,
            0x01..=0x06 => Control::Knob(id - 1),
            0x07..=0x0e => Control::Round(id - 0x07),
            _ => match SQUARE_IDS.iter().position(|&s| s == id) {
                Some(i) => Control::Square(i as u8),
                None => Control::Unknown(id),
            },
        }
    }

    /// The id the device uses for LED colour commands (round buttons only).
    pub fn device_id(&self) -> Option<u8> {
        match *self {
            Control::Wheel => Some(0),
            Control::Knob(i) => Some(i + 1),
            Control::Round(i) => Some(0x07 + i),
            Control::Square(i) => SQUARE_IDS.get(i as usize).copied(),
            Control::Key(_) => None,
            Control::Unknown(id) => Some(id),
        }
    }

    pub fn name(&self) -> String {
        match *self {
            Control::Wheel => t!("Wheel").into(),
            Control::Knob(i) => {
                [t!("Knob left top"), t!("Knob left middle"), t!("Knob left bottom"), t!("Knob right top"), t!("Knob right middle"), t!("Knob right bottom")]
                    [(i as usize).min(5)]
                .into()
            }
            Control::Round(i) => t!("Round button {n}", n = i + 1),
            Control::Square(i) => t!("Button {name}", name = crate::i18n::tr(SQUARE_NAMES[i as usize])),
            Control::Key(i) => t!("Touch key {n}", n = i + 1),
            Control::Unknown(id) => t!("Unknown button {id}", id = format!("0x{id:02x}")),
        }
    }
}

/// Something the console reported.
#[derive(Clone, Debug, PartialEq)]
pub enum InputEvent {
    Pressed(Control),
    Released(Control),
    Turned(Control, i8),
    /// Touch on the main screen (x 0..480, y 0..270).
    Touch {
        x: u16,
        y: u16,
        id: u8,
        ended: bool,
    },
    /// Touch on the wheel screen (x,y 0..240).
    WheelTouch {
        x: u16,
        y: u16,
        id: u8,
        ended: bool,
    },
    /// Reply to a request we sent (serial number, version, draw ack...).
    Reply {
        command: u8,
        transaction: u8,
        data: Vec<u8>,
    },
}

pub fn decode(payload: &[u8]) -> Option<InputEvent> {
    if payload.len() < 3 {
        return None;
    }
    let len = (payload[0] as usize).clamp(3, payload.len());
    let command = payload[1];
    let transaction = payload[2];
    let data = &payload[3..len.max(3)];
    let data_full = &payload[3..];
    match command {
        cmd::BUTTON if data.len() >= 2 => {
            let c = Control::from_button_id(data[0]);
            Some(if data[1] == 0 { InputEvent::Pressed(c) } else { InputEvent::Released(c) })
        }
        cmd::KNOB if data.len() >= 2 => Some(InputEvent::Turned(Control::from_button_id(data[0]), data[1] as i8)),
        cmd::TOUCH | cmd::TOUCH_END | cmd::TOUCH_WHEEL | cmd::TOUCH_END_WHEEL if data_full.len() >= 6 => {
            let x = u16::from_be_bytes([data_full[1], data_full[2]]);
            let y = u16::from_be_bytes([data_full[3], data_full[4]]);
            let id = data_full[5];
            let ended = command == cmd::TOUCH_END || command == cmd::TOUCH_END_WHEEL;
            Some(if command == cmd::TOUCH || command == cmd::TOUCH_END {
                InputEvent::Touch { x, y, id, ended }
            } else {
                InputEvent::WheelTouch { x, y, id, ended }
            })
        }
        _ => Some(InputEvent::Reply { command, transaction, data: data_full.to_vec() }),
    }
}

/// Builds the inner message `[len, command, transaction, data...]`.
pub fn message(command: u8, transaction: u8, data: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(3 + data.len());
    // A longer message (a picture) says 0xff here on purpose: the console takes its real
    // length from the long frame header (`frame`), and draws those pictures every day.
    m.push((3 + data.len()).min(0xff) as u8);
    m.push(command);
    m.push(transaction);
    m.extend_from_slice(data);
    m
}

/// Wraps a message in the host -> device frame header.
pub fn frame(msg: &[u8]) -> Vec<u8> {
    let mut out;
    if msg.len() > 0xff {
        out = vec![0u8; 14];
        out[0] = 0x82;
        out[1] = 0xff;
        out[6..10].copy_from_slice(&(msg.len() as u32).to_be_bytes());
    } else {
        out = vec![0u8; 6];
        out[0] = 0x82;
        out[1] = 0x80u8.wrapping_add(msg.len() as u8);
    }
    out.extend_from_slice(msg);
    out
}

/// Splits the device -> host byte stream into payloads.
#[derive(Default)]
pub struct FrameParser {
    buf: Vec<u8>,
}

impl FrameParser {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let Some(pos) = self.buf.iter().position(|&b| b == 0x82) else {
                self.buf.clear();
                break;
            };
            if self.buf.len() < pos + 2 {
                self.buf.drain(..pos);
                break;
            }
            let len = self.buf[pos + 1] as usize;
            let end = pos + 2 + len;
            if self.buf.len() < end {
                self.buf.drain(..pos);
                break;
            }
            out.push(self.buf[pos + 2..end].to_vec());
            self.buf.drain(..end);
        }
        out
    }
}

/// A drawable screen area on the console.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub id: [u8; 2],
    pub width: u16,
    pub height: u16,
    pub big_endian: bool,
}

pub const DISPLAY_LEFT: Display = Display { id: [0, b'L'], width: 60, height: 270, big_endian: false };
pub const DISPLAY_CENTER: Display = Display { id: [0, b'A'], width: 360, height: 270, big_endian: false };
pub const DISPLAY_RIGHT: Display = Display { id: [0, b'R'], width: 60, height: 270, big_endian: false };
pub const DISPLAY_WHEEL: Display = Display { id: [0, b'W'], width: 240, height: 240, big_endian: true };
/// Newer firmware: one combined 480x270 screen.
pub const DISPLAY_MAIN: Display = Display { id: [0, b'M'], width: 480, height: 270, big_endian: false };

/// Converts RGBA pixels to the device's 16-bit colour format.
pub fn to_rgb565(rgba: &[u8], big_endian: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() / 2);
    for px in rgba.as_chunks::<4>().0 {
        let v: u16 = ((px[0] as u16 >> 3) << 11) | ((px[1] as u16 >> 2) << 5) | (px[2] as u16 >> 3);
        if big_endian {
            out.extend_from_slice(&v.to_be_bytes());
        } else {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

/// Data for a framebuffer command: display id, x, y, w, h, pixels.
pub fn framebuffer_data(d: Display, x: u16, y: u16, w: u16, h: u16, rgba: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(10 + (w as usize * h as usize * 2));
    data.extend_from_slice(&d.id);
    for v in [x, y, w, h] {
        data.extend_from_slice(&v.to_be_bytes());
    }
    data.extend_from_slice(&to_rgb565(rgba, d.big_endian));
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_consoles_button_and_knob_frames_are_decoded() {
        let mut p = FrameParser::default();
        let frames = p.push(&[0x82, 0x05, 0x05, 0x00, 0x00, 0x07, 0x00, 0x82, 0x05]);
        assert_eq!(frames.len(), 1);
        assert_eq!(decode(&frames[0]), Some(InputEvent::Pressed(Control::Round(0))));
        let frames = p.push(&[0x05, 0x01, 0x00, 0x01, 0xff]);
        assert_eq!(decode(&frames[0]), Some(InputEvent::Turned(Control::Knob(0), -1)));
    }

    #[test]
    fn a_long_message_says_its_length_in_its_frame() {
        let f = frame(&vec![0u8; 300]);
        assert_eq!(f.len(), 314);
        assert_eq!(&f[6..10], &300u32.to_be_bytes());
    }
}
