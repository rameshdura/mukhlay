use crate::config::Shortcut;
use std::sync::mpsc::Sender;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum HotkeyEvent {
    StartPressed,
    StopPressed,
    Captured(Shortcut),
}

#[derive(Debug, Clone)]
pub struct HotkeyConfig {
    pub start: Shortcut,
    pub stop: Shortcut,
    pub toggle_mode: bool,
    pub suppress: bool,
}

#[cfg(windows)]
pub struct HotkeyManager {
    inner: win_impl::HotkeyManagerInner,
}

#[cfg(not(windows))]
pub struct HotkeyManager;

impl HotkeyManager {
    pub fn start(
        initial: HotkeyConfig,
        tx: Sender<HotkeyEvent>,
        wake_ui: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        #[cfg(windows)]
        {
            Self {
                inner: win_impl::HotkeyManagerInner::start(initial, tx, wake_ui),
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (initial, tx, wake_ui);
            // TODO(macos): Implement global keyboard hook via CGEventTap
            // (requires Accessibility permission in System Settings).
            Self
        }
    }

    pub fn update_config(&self, config: HotkeyConfig) {
        #[cfg(windows)]
        self.inner.update_config(config);
        #[cfg(not(windows))]
        let _ = config;
    }

    pub fn set_capturing(&self, capturing: bool) {
        #[cfg(windows)]
        self.inner.set_capturing(capturing);
        #[cfg(not(windows))]
        let _ = capturing;
    }
}

#[cfg(windows)]
mod win_impl {
    use super::{HotkeyConfig, HotkeyEvent};
    use crate::config::{is_modifier_vk, Shortcut};
    use std::collections::HashSet;
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex, OnceLock};
    use std::thread;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
        UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL,
        WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    struct HookState {
        config: HotkeyConfig,
        capturing: bool,
        pressed_vks: HashSet<u32>,
        pending_modifier_tap: Option<u32>,
        tx: Sender<HotkeyEvent>,
        wake_ui: Option<Arc<dyn Fn() + Send + Sync>>,
    }

    static HOOK_STATE: OnceLock<Arc<Mutex<HookState>>> = OnceLock::new();

    pub struct HotkeyManagerInner {
        state: Arc<Mutex<HookState>>,
    }

    impl HotkeyManagerInner {
        pub fn start(
            initial: HotkeyConfig,
            tx: Sender<HotkeyEvent>,
            wake_ui: Arc<dyn Fn() + Send + Sync>,
        ) -> Self {
            let state = HOOK_STATE
                .get_or_init(|| {
                    Arc::new(Mutex::new(HookState {
                        config: initial.clone(),
                        capturing: false,
                        pressed_vks: HashSet::new(),
                        pending_modifier_tap: None,
                        tx: tx.clone(),
                        wake_ui: Some(wake_ui.clone()),
                    }))
                })
                .clone();

            {
                let mut guard = state.lock().unwrap();
                guard.config = initial;
                guard.tx = tx;
                guard.wake_ui = Some(wake_ui);
            }

            thread::Builder::new()
                .name("mukhlay-hotkey-hook".into())
                .spawn(|| unsafe {
                    let hmod = GetModuleHandleW(None).unwrap_or_default();
                    let hook: HHOOK =
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), hmod, 0)
                            .expect("Failed to install WH_KEYBOARD_LL hook");

                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    let _ = UnhookWindowsHookEx(hook);
                })
                .expect("Failed to spawn hotkey thread");

            Self { state }
        }

        pub fn update_config(&self, config: HotkeyConfig) {
            if let Ok(mut guard) = self.state.lock() {
                guard.config = config;
            }
        }

        pub fn set_capturing(&self, capturing: bool) {
            if let Ok(mut guard) = self.state.lock() {
                guard.capturing = capturing;
                guard.pending_modifier_tap = None;
            }
        }
    }

    fn is_vk_down(vk: i32) -> bool {
        unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }

    fn current_modifiers() -> (bool, bool, bool, bool) {
        let ctrl = is_vk_down(VK_CONTROL.0 as i32);
        let alt = is_vk_down(VK_MENU.0 as i32);
        let shift = is_vk_down(VK_SHIFT.0 as i32);
        let win = is_vk_down(VK_LWIN.0 as i32) || is_vk_down(VK_RWIN.0 as i32);
        (ctrl, alt, shift, win)
    }

    fn matches_shortcut(
        sc: &Shortcut,
        vk: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
    ) -> bool {
        if sc.vk != vk {
            return false;
        }
        if is_modifier_vk(vk) && !sc.ctrl && !sc.alt && !sc.shift && !sc.win {
            return true;
        }
        sc.ctrl == ctrl && sc.alt == alt && sc.shift == shift && sc.win == win
    }

    unsafe extern "system" fn low_level_keyboard_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code < 0 {
            return CallNextHookEx(None, code, wparam, lparam);
        }

        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if (kb.flags.0 & LLKHF_INJECTED.0) != 0 {
            return CallNextHookEx(None, code, wparam, lparam);
        }

        let msg = wparam.0 as u32;
        let is_keydown = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_keyup = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        let vk = kb.vkCode;

        let mut suppress = false;

        if let Some(state_arc) = HOOK_STATE.get() {
            if let Ok(mut state) = state_arc.lock() {
                if is_keydown {
                    let first_press = state.pressed_vks.insert(vk);
                    if first_press {
                        let (ctrl, alt, shift, win) = current_modifiers();
                        if state.capturing {
                            if is_modifier_vk(vk) {
                                state.pending_modifier_tap = Some(vk);
                            } else {
                                state.pending_modifier_tap = None;
                                state.capturing = false;
                                let captured = Shortcut::combo(ctrl, alt, shift, win, vk);
                                let _ = state.tx.send(HotkeyEvent::Captured(captured));
                                if let Some(wake) = &state.wake_ui {
                                    wake();
                                }
                            }
                            suppress = true;
                        } else if matches_shortcut(&state.config.start, vk, ctrl, alt, shift, win) {
                            let _ = state.tx.send(HotkeyEvent::StartPressed);
                            if let Some(wake) = &state.wake_ui {
                                wake();
                            }
                            suppress = state.config.suppress;
                        } else if !state.config.toggle_mode
                            && matches_shortcut(&state.config.stop, vk, ctrl, alt, shift, win)
                        {
                            let _ = state.tx.send(HotkeyEvent::StopPressed);
                            if let Some(wake) = &state.wake_ui {
                                wake();
                            }
                            suppress = state.config.suppress;
                        }
                    } else if state.capturing {
                        suppress = true;
                    }
                } else if is_keyup {
                    state.pressed_vks.remove(&vk);
                    if state.capturing {
                        if let Some(mod_vk) = state.pending_modifier_tap.take() {
                            if mod_vk == vk {
                                state.capturing = false;
                                let _ = state.tx.send(HotkeyEvent::Captured(Shortcut::single(vk)));
                                if let Some(wake) = &state.wake_ui {
                                    wake();
                                }
                            }
                        }
                        suppress = true;
                    }
                }
            }
        }

        if suppress {
            LRESULT(1)
        } else {
            CallNextHookEx(None, code, wparam, lparam)
        }
    }
}
