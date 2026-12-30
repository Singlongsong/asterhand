//! Per-user Windows sign-in registration. The switch lives in HKCU, needs no administrator rights and starts only this user's AsterHand.
use anyhow::{Context, Result, bail};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, RRF_RT_REG_SZ, REG_SZ, RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW};
use windows::core::HSTRING;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "AsterHand";

/// Command Explorer runs at sign-in: this exact executable, with no terminal or script host involved.
pub fn command() -> Result<String> {
    let exe = std::env::current_exe().context("无法确定 AsterHand 可执行文件路径")?;
    Ok(exe.display().to_string())
}

fn value() -> Option<String> {
    unsafe {
        let run = HSTRING::from(RUN);
        let name = HSTRING::from(VALUE);
        let mut buf = [0u16; 32_768];
        let mut bytes = (buf.len() * size_of::<u16>()) as u32;
        let rc = RegGetValueW(HKEY_CURRENT_USER, &run, &name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes));
        if rc.0 != 0 {
            return None;
        }
        let len = (bytes as usize / size_of::<u16>()).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]).trim_end_matches('\0').to_string())
    }
}

/// Enabled only while the Run entry points at this running executable (a moved folder therefore shows Off until enabled again).
pub fn enabled() -> bool {
    let Ok(want) = command() else { return false };
    value().is_some_and(|got| got.eq_ignore_ascii_case(&want))
}

/// Add, update or remove the HKCU Run value. Other programs' entries are never touched.
pub fn set(yes: bool) -> Result<()> {
    let run = HSTRING::from(RUN);
    let name = HSTRING::from(VALUE);
    let cmd = if yes { Some(command()?) } else { None };
    let mut key = HKEY::default();
    let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &run, Some(0), KEY_READ | KEY_WRITE, &mut key) };
    if opened.0 != 0 {
        bail!("无法打开当前用户的开机启动注册表项（Windows 错误 {}）", opened.0);
    }
    if yes {
        let wide: Vec<u16> = cmd.unwrap().encode_utf16().chain(std::iter::once(0)).collect();
        let data = unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * size_of::<u16>()) };
        let rc = unsafe { RegSetValueExW(key, &name, None, REG_SZ, Some(data)) };
        let _ = unsafe { RegCloseKey(key) };
        if rc.0 != 0 {
            bail!("无法写入开机启动项（Windows 错误 {}）", rc.0);
        }
    } else {
        let rc = unsafe { RegDeleteValueW(key, &name) };
        let _ = unsafe { RegCloseKey(key) };
        // ERROR_FILE_NOT_FOUND: already off, which is the requested state.
        if rc.0 != 0 && rc.0 != 2 {
            bail!("无法删除开机启动项（Windows 错误 {}）", rc.0);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Restores the user's Run entry even if an assertion unwinds.
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = set(false);
        }
    }

    #[test]
    #[ignore = "writes the real HKCU Run entry; run manually in an unrestricted interactive desktop session"]
    fn run_entry_round_trip_points_at_this_executable() {
        let _restore = Restore;
        set(true).unwrap();
        assert!(enabled());
        let recorded = value().unwrap();
        assert_eq!(recorded, command().unwrap());
        assert!(std::path::Path::new(&recorded).is_file());
        set(false).unwrap();
        assert!(!enabled());
        assert!(value().is_none());
    }
}
