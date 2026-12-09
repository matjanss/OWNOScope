//! macOS: a "Window" menu in the menu bar. The system lists every open window in it, the
//! minimized ones too, so that one hidden behind the others (a view in a window of its
//! own) can be found and brought forward. Only the menu itself is made here.

use objc2::sel;
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSString, ns_string};

/// Add the menu to the application's menu bar, once. Call it on the main thread after
/// the event loop has made the application (from the window's creation callback).
pub fn add_window_menu() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: plain AppKit calls on the main thread, with the selectors the responder
    // chain answers (`NSWindow` and `NSApplication` implement all of them).
    unsafe {
        let Some(bar) = app.mainMenu() else { return };
        let title = ns_string!("Window");
        if bar.itemWithTitle(title).is_some() {
            return;
        }
        let menu = NSMenu::initWithTitle(mtm.alloc(), title);
        let key = NSString::from_str;
        menu.addItemWithTitle_action_keyEquivalent(ns_string!("Minimize"), Some(sel!(performMiniaturize:)), &key("m"));
        menu.addItemWithTitle_action_keyEquivalent(ns_string!("Zoom"), Some(sel!(performZoom:)), &key(""));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItemWithTitle_action_keyEquivalent(
            ns_string!("Bring All to Front"),
            Some(sel!(arrangeInFront:)),
            &key(""),
        );
        let item = NSMenuItem::new(mtm);
        item.setSubmenu(Some(&menu));
        bar.addItem(&item);
        // The system now keeps the list of windows at the end of this menu.
        app.setWindowsMenu(Some(&menu));
    }
}
