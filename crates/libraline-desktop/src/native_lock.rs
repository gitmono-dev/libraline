//! AppKit sends shortcuts to the active input method before GPUI when marked
//! text exists. Handle only our explicit emergency chord in the main window.
use super::*;
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSApplication, NSEvent, NSEventMask, NSEventModifierFlags as Flags};
use std::ptr::NonNull;

pub(super) struct Monitor(Retained<AnyObject>);

impl Monitor {
    pub(super) fn install(w: &mut Window, cx: &mut Context<Desktop>) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let weak = cx.weak_entity();
        let ctx = w.to_async(cx);
        let block = block2::RcBlock::new(move |ptr: NonNull<NSEvent>| {
            // SAFETY: AppKit lends a non-null event during this callback only.
            let e = unsafe { ptr.as_ref() };
            let chord = Flags::Command | Flags::Control;
            let mask = chord | Flags::Option | Flags::Shift | Flags::Function;
            if e.modifierFlags() & mask != chord
                || !e
                    .charactersIgnoringModifiers()
                    .is_some_and(|s| s.to_string().eq_ignore_ascii_case("l"))
            {
                return ptr.as_ptr();
            }
            let app = NSApplication::sharedApplication(mtm);
            let Some(main) = app.mainWindow() else {
                return ptr.as_ptr();
            };
            if !main.isKeyWindow()
                || e.windowNumber() != main.windowNumber()
                || app.modalWindow().is_some()
            {
                return ptr.as_ptr();
            }
            let handled = weak
                .update_in(&mut ctx.clone(), |h, w, cx| {
                    if !w.is_window_active() || !h.has_active_excerpts() {
                        return false;
                    }
                    h.act(Op::CrossLock, w, cx);
                    true
                })
                .unwrap_or(false);
            if handled {
                std::ptr::null_mut()
            } else {
                ptr.as_ptr()
            }
        });
        // SAFETY: Local monitors run on the main thread. The block returns
        // the incoming event untouched or null to consume a handled shortcut.
        unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block)
        }
        .map(Self)
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: This opaque token came from AppKit and has one owner.
        unsafe { NSEvent::removeMonitor(&self.0) }
    }
}
