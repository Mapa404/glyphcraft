//! ⌘Q on macOS normally ends the program on the spot. Point the "Quit" menu
//! item at the window's close button instead, so unsaved work is asked about.
//! (Quitting from the Dock or shutting down still ends at once; what was not
//! saved is then written to the autosave and offered at the next start.)

#[cfg(target_os = "macos")]
pub fn route_quit_to_window_close() -> bool {
    use objc2::sel;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;

    let Some(mtm) = MainThreadMarker::new() else { return false };
    let app = NSApplication::sharedApplication(mtm);
    let windows = app.windows();
    let (Some(window), Some(menu)) = (windows.first(), unsafe { app.mainMenu() }) else { return false };
    let mut done = false;
    unsafe {
        for i in 0..menu.numberOfItems() {
            let Some(sub) = menu.itemAtIndex(i).and_then(|item| item.submenu()) else { continue };
            for j in 0..sub.numberOfItems() {
                let Some(item) = sub.itemAtIndex(j) else { continue };
                if item.action() == Some(sel!(terminate:)) {
                    item.setTarget(Some(window));
                    item.setAction(Some(sel!(performClose:)));
                    done = true;
                }
            }
        }
    }
    done
}

#[cfg(not(target_os = "macos"))]
pub fn route_quit_to_window_close() -> bool {
    false
}

/// The items of the application menu, which the window library makes in
/// English only.
#[cfg(target_os = "macos")]
fn app_menu() -> Option<objc2::rc::Retained<objc2_app_kit::NSMenu>> {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;

    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    unsafe { app.mainMenu()?.itemAtIndex(0)?.submenu() }
}

/// Write the application menu in the language of the interface.
#[cfg(target_os = "macos")]
pub fn name_app_menu() {
    use crate::i18n::{t, T};
    use objc2::sel;
    use objc2_foundation::NSString;

    let Some(menu) = app_menu() else { return };
    unsafe {
        for i in 0..menu.numberOfItems() {
            let Some(item) = menu.itemAtIndex(i) else { continue };
            let action = item.action();
            let text = if item.submenu().is_some() {
                T::MacServices
            } else if action == Some(sel!(orderFrontStandardAboutPanel:)) {
                T::MacAbout
            } else if action == Some(sel!(hide:)) {
                T::MacHide
            } else if action == Some(sel!(hideOtherApplications:)) {
                T::MacHideOthers
            } else if action == Some(sel!(unhideAllApplications:)) {
                T::MacShowAll
            } else if action == Some(sel!(performClose:)) || action == Some(sel!(terminate:)) {
                T::MacQuit
            } else {
                continue;
            };
            item.setTitle(&NSString::from_str(t(text)));
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn name_app_menu() {}

/// For checks (debug builds): what the application menu says.
#[cfg(all(target_os = "macos", debug_assertions))]
pub fn app_menu_titles() -> Vec<String> {
    let Some(menu) = app_menu() else { return vec![] };
    unsafe { (0..menu.numberOfItems()).filter_map(|i| menu.itemAtIndex(i)).filter(|item| !item.isSeparatorItem()).map(|item| item.title().to_string()).collect() }
}

/// For checks (debug builds): press the Quit menu item as ⌘Q would.
#[cfg(all(target_os = "macos", debug_assertions))]
pub fn press_quit_item() -> bool {
    use objc2::sel;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;

    let Some(mtm) = MainThreadMarker::new() else { return false };
    let app = NSApplication::sharedApplication(mtm);
    let Some(menu) = (unsafe { app.mainMenu() }) else { return false };
    unsafe {
        for i in 0..menu.numberOfItems() {
            let Some(sub) = menu.itemAtIndex(i).and_then(|item| item.submenu()) else { continue };
            for j in 0..sub.numberOfItems() {
                let quits = sub.itemAtIndex(j).is_some_and(|it| it.action() == Some(sel!(performClose:)) || it.action() == Some(sel!(terminate:)));
                if quits {
                    sub.performActionForItemAtIndex(j);
                    return true;
                }
            }
        }
    }
    false
}

/// For checks (debug builds): end the program as the Dock's "Quit" does.
#[cfg(all(target_os = "macos", debug_assertions))]
pub fn terminate_like_the_dock() {
    use objc2::runtime::AnyObject;
    use objc2::{msg_send, sel};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;

    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        // queued on the run loop, as the Dock's request arrives between frames
        let nothing: *const AnyObject = std::ptr::null();
        unsafe {
            let _: () = msg_send![&*app, performSelector: sel!(terminate:), withObject: nothing, afterDelay: 0.1f64];
        }
    }
}

// Elsewhere the checks above have nothing to press: they do nothing.
#[cfg(all(not(target_os = "macos"), debug_assertions))]
pub fn app_menu_titles() -> Vec<String> {
    vec![]
}

#[cfg(all(not(target_os = "macos"), debug_assertions))]
pub fn press_quit_item() -> bool {
    false
}

#[cfg(all(not(target_os = "macos"), debug_assertions))]
pub fn terminate_like_the_dock() {}
