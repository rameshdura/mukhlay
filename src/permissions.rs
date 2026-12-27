//! macOS privacy permissions Mukhlay needs to work outside its own window.
//!
//! - Input Monitoring (`CGPreflightListenEventAccess`): lets the global
//!   shortcut event tap hear key presses while another app is focused.
//! - Accessibility (`AXIsProcessTrusted`): lets the active (suppressing)
//!   event tap run and lets Mukhlay post synthetic keystrokes.
//! - Post-event access (`CGPreflightPostEventAccess`): the specific grant
//!   for synthesizing keyboard events into other apps.
//!
//! On Windows/Linux every check reports granted, so the UI banner and the
//! typer guard are macOS-only in practice.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionStatus {
    pub input_monitoring: bool,
    pub accessibility: bool,
    pub post_event: bool,
}

impl PermissionStatus {
    pub fn all_granted(&self) -> bool {
        self.input_monitoring && self.accessibility && self.post_event
    }

    /// Short human list of what is missing, e.g. "Input Monitoring, Accessibility".
    pub fn missing_summary(&self) -> String {
        let mut missing = Vec::new();
        if !self.input_monitoring {
            missing.push("Input Monitoring");
        }
        if !self.accessibility {
            missing.push("Accessibility");
        }
        if !self.post_event {
            missing.push("Accessibility (typing into other apps)");
        }
        missing.join(", ")
    }
}

pub fn status() -> PermissionStatus {
    #[cfg(target_os = "macos")]
    {
        mac_impl::status()
    }
    #[cfg(not(target_os = "macos"))]
    {
        PermissionStatus {
            input_monitoring: true,
            accessibility: true,
            post_event: true,
        }
    }
}

/// Ask macOS for Input Monitoring (shows the system prompt the first time)
/// and open the matching System Settings pane so the toggle is one click away.
/// Returns the status after the request; the grant itself only takes effect
/// after Mukhlay is fully quit and relaunched.
pub fn request_input_monitoring() -> PermissionStatus {
    #[cfg(target_os = "macos")]
    {
        mac_impl::request_input_monitoring();
        mac_impl::open_settings("Privacy_ListenEvent");
    }
    status()
}

/// Ask macOS for Accessibility (system prompt) plus post-event access, and
/// open the Accessibility pane in System Settings.
pub fn request_accessibility() -> PermissionStatus {
    #[cfg(target_os = "macos")]
    {
        mac_impl::request_accessibility();
        mac_impl::request_post_event();
        mac_impl::open_settings("Privacy_Accessibility");
    }
    status()
}

#[cfg(target_os = "macos")]
mod mac_impl {
    use super::PermissionStatus;
    use std::ffi::c_void;
    use std::ptr;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPreflightListenEventAccess() -> bool;
        fn CGRequestListenEventAccess() -> bool;
        fn CGPreflightPostEventAccess() -> bool;
        fn CGRequestPostEventAccess() -> bool;
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
        static kAXTrustedCheckOptionPrompt: *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
        static kCFBooleanTrue: *const c_void;
        // Callback tables; only their addresses are passed to CFDictionaryCreate.
        static kCFTypeDictionaryKeyCallBacks: u8;
        static kCFTypeDictionaryValueCallBacks: u8;
    }

    pub fn status() -> PermissionStatus {
        unsafe {
            PermissionStatus {
                input_monitoring: CGPreflightListenEventAccess(),
                accessibility: AXIsProcessTrusted(),
                post_event: CGPreflightPostEventAccess(),
            }
        }
    }

    pub fn request_input_monitoring() {
        unsafe {
            let _ = CGRequestListenEventAccess();
        }
    }

    pub fn request_post_event() {
        unsafe {
            let _ = CGRequestPostEventAccess();
        }
    }

    pub fn request_accessibility() {
        unsafe {
            let key = kAXTrustedCheckOptionPrompt;
            let value = kCFBooleanTrue;
            let options = CFDictionaryCreate(
                ptr::null(),
                &key,
                &value,
                1,
                ptr::addr_of!(kCFTypeDictionaryKeyCallBacks) as *const c_void,
                ptr::addr_of!(kCFTypeDictionaryValueCallBacks) as *const c_void,
            );
            if !options.is_null() {
                // Prompting is asynchronous; the return value is the
                // pre-prompt trust state, so it is intentionally ignored.
                let _ = AXIsProcessTrustedWithOptions(options);
                CFRelease(options);
            } else {
                let _ = AXIsProcessTrustedWithOptions(ptr::null());
            }
        }
    }

    pub fn open_settings(pane: &str) {
        let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
}
