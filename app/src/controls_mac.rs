//! Reading a native control's value without assuming its class. A slot can end up pointing at
//! another kind of control (a stale tag after the window was rebuilt), and asking a control for
//! a selector it does not have ends the app; these ask only the classes that have it.

use objc2::rc::Retained;
use objc2_app_kit::{NSButton, NSColor, NSColorWell, NSComboBox, NSControl, NSPopUpButton, NSSegmentedControl};

/// The chosen item of a pop-up, combo box or segmented control; -1 for none or another control.
pub fn chosen(c: &NSControl) -> isize {
    if let Some(p) = c.downcast_ref::<NSPopUpButton>() {
        p.indexOfSelectedItem()
    } else if let Some(b) = c.downcast_ref::<NSComboBox>() {
        b.indexOfSelectedItem()
    } else if let Some(s) = c.downcast_ref::<NSSegmentedControl>() {
        s.selectedSegment()
    } else {
        -1
    }
}

/// Whether a checkbox or radio button is on; false for another control.
pub fn is_on(c: &NSControl) -> bool {
    c.downcast_ref::<NSButton>().is_some_and(|b| b.state() != 0)
}

/// The colour of a colour well; None for another control.
pub fn color(c: &NSControl) -> Option<Retained<NSColor>> {
    c.downcast_ref::<NSColorWell>().map(|w| w.color())
}
