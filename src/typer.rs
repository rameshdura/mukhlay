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

    #[cfg(not(windows))]
    {
        let _ = (final_text, mode);
        // TODO(macos): Implement via CGEventKeyboardSetUnicodeString + CGEventPost,
        // or clipboard paste (Cmd+V) using arboard + CGEvent.
        Ok(())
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
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_CONTROL, VK_V,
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
