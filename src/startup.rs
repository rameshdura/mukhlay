use anyhow::Result;
use std::env;
use winreg::enums::*;
use winreg::RegKey;

const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Mukhlay";

pub fn set_launch_on_startup(enabled: bool) -> Result<()> {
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
