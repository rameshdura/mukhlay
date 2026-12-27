use crate::config::TypingMode;
use anyhow::Result;

pub fn type_text(text: &str, mode: TypingMode, append_space: bool) -> Result<()> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let final_text = if append_space {
        format!("{trimmed} ")
    } else {
        trimmed.to_string()
    };

    #[cfg(windows)]
    {
        win_impl::type_text_impl(&final_text, mode)
    }

    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = (final_text, mode);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        mac_impl::type_text_impl(&final_text, mode)
    }
}

#[cfg(windows)]
mod win_impl {
    use crate::config::TypingMode;
    use anyhow::Result;
    use arboard::Clipboard;
    use std::mem::size_of;
    use std::thread;
    use std::time::Duration;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
        VIRTUAL_KEY, VK_CONTROL, VK_V,
    };

    pub fn type_text_impl(final_text: &str, mode: TypingMode) -> Result<()> {
        match mode {
            TypingMode::SendInputUnicode => send_unicode_text(final_text),
            TypingMode::ClipboardPaste => paste_via_clipboard(final_text),
        }
    }

    fn send_unicode_text(text: &str) -> Result<()> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut inputs = Vec::with_capacity(utf16.len() * 2);

        for unit in utf16 {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }

        // Send in chunks to avoid hitting Windows input buffer limits on long utterances.
        for chunk in inputs.chunks(128) {
            unsafe {
                SendInput(chunk, size_of::<INPUT>() as i32);
            }
            thread::sleep(Duration::from_millis(2));
        }

        Ok(())
    }

    fn paste_via_clipboard(text: &str) -> Result<()> {
        let mut clipboard = Clipboard::new()?;
        let previous = clipboard.get_text().ok();
        clipboard.set_text(text.to_string())?;
        thread::sleep(Duration::from_millis(20));

        let inputs = [
            vk_input(VK_CONTROL, false),
            vk_input(VK_V, false),
            vk_input(VK_V, true),
            vk_input(VK_CONTROL, true),
        ];
        unsafe {
            SendInput(&inputs, size_of::<INPUT>() as i32);
        }

        // Wait briefly for the target app to read the clipboard before restoring.
        thread::sleep(Duration::from_millis(120));
        if let Some(prev) = previous {
            let _ = clipboard.set_text(prev);
        }
        Ok(())
    }

    fn vk_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if key_up {
                        KEYEVENTF_KEYUP
                    } else {
                        Default::default()
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }
}

#[cfg(target_os = "macos")]
mod mac_impl {
    use crate::config::TypingMode;
    use anyhow::{anyhow, Result};
    use arboard::Clipboard;
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    use std::thread;
    use std::time::Duration;

    const KEY_V: u16 = 0x09;
    const KEY_COMMAND: u16 = 0x37;

    pub fn type_text_impl(text: &str, mode: TypingMode) -> Result<()> {
        // Synthetic keystrokes are silently dropped by macOS without
        // Accessibility / post-event access, which used to look like a
        // successful type. Fail loudly so the UI can say what is missing.
        let perm = crate::permissions::status();
        if !perm.accessibility || !perm.post_event {
            return Err(anyhow!(
                "macOS Accessibility permission missing: enable Mukhlay in System Settings > Privacy & Security > Accessibility, then quit fully and relaunch"
            ));
        }
        match mode {
            TypingMode::SendInputUnicode => send_unicode_text(text),
            TypingMode::ClipboardPaste => paste_via_clipboard(text),
        }
    }

    fn send_unicode_text(text: &str) -> Result<()> {
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
            .map_err(|_| anyhow!("Could not create macOS keyboard event source"))?;

        // CGEventKeyboardSetUnicodeString accepts at most 20 UTF-16 code units per event.
        let mut chunk = String::new();
        let mut units = 0;
        for ch in text.chars() {
            let width = ch.len_utf16();
            if units + width > 20 {
                post_unicode_chunk(&source, &chunk)?;
                chunk.clear();
                units = 0;
            }
            chunk.push(ch);
            units += width;
        }
        if !chunk.is_empty() {
            post_unicode_chunk(&source, &chunk)?;
        }
        Ok(())
    }

    fn post_unicode_chunk(source: &CGEventSource, chunk: &str) -> Result<()> {
        // Post at the session tap (not HID) so our own hotkey tap and other
        // HID-level taps do not intercept the synthetic events, and clear
        // modifier flags explicitly so a held shortcut modifier cannot
        // turn the text into a shortcut in the receiving app.
        let down = CGEvent::new_keyboard_event(source.clone(), 0, true)
            .map_err(|_| anyhow!("Could not create macOS key-down event"))?;
        down.set_flags(CGEventFlags::CGEventFlagNull);
        down.set_string(chunk);
        down.post(CGEventTapLocation::Session);

        let up = CGEvent::new_keyboard_event(source.clone(), 0, false)
            .map_err(|_| anyhow!("Could not create macOS key-up event"))?;
        up.set_flags(CGEventFlags::CGEventFlagNull);
        up.set_string(chunk);
        up.post(CGEventTapLocation::Session);
        thread::sleep(Duration::from_millis(5));
        Ok(())
    }

    fn paste_via_clipboard(text: &str) -> Result<()> {
        // Pasteboard swap + synthetic Cmd+V: inserts at the active cursor
        // in the focused app, with full Devanagari shaping intact. This is
        // the reliable macOS insertion path; direct Unicode CGEvents can
        // be silently dropped by the receiving app.
        let mut clipboard = Clipboard::new()?;
        let previous = clipboard.get_text().ok();
        clipboard.set_text(text.to_string())?;
        // Let the pasteboard settle before the target app reads it.
        thread::sleep(Duration::from_millis(60));

        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
            .map_err(|_| anyhow!("Could not create macOS keyboard event source"))?;
        let cmd = CGEventFlags::CGEventFlagCommand;
        for (keycode, key_down, flags) in [
            (KEY_COMMAND, true, cmd),
            (KEY_V, true, cmd),
            (KEY_V, false, cmd),
            (KEY_COMMAND, false, CGEventFlags::CGEventFlagNull),
        ] {
            let event = CGEvent::new_keyboard_event(source.clone(), keycode, key_down)
                .map_err(|_| anyhow!("Could not create macOS paste key event"))?;
            event.set_flags(flags);
            event.post(CGEventTapLocation::Session);
            thread::sleep(Duration::from_millis(12));
        }

        // Give the focused app time to read the clipboard before restoring
        // it (Electron/browser fields can be slow). Only restore if the
        // clipboard still holds our text, so a copy the user made in the
        // meantime is never clobbered.
        thread::sleep(Duration::from_millis(350));
        if clipboard.get_text().ok().as_deref() == Some(text) {
            if let Some(previous) = previous {
                let _ = clipboard.set_text(previous);
            }
        }
        Ok(())
    }
}
