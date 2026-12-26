use anyhow::Result;

#[cfg(windows)]
pub fn set_launch_on_startup(enabled: bool) -> Result<()> {
    use std::env;
    use winreg::enums::*;
    use winreg::RegKey;

    const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "Mukhlay";

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY_PATH)?;

    if enabled {
        let exe_path = env::current_exe()?;
        let cmd = format!("\"{}\" --minimized", exe_path.display());
        key.set_value(VALUE_NAME, &cmd)?;
    } else {
        let _ = key.delete_value(VALUE_NAME);
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn set_launch_on_startup(_enabled: bool) -> Result<()> {
    // TODO(macos): Write/remove ~/Library/LaunchAgents/com.yohostudio.mukhlay.plist
    Ok(())
}
