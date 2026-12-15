//! 当前用户的 Taskly 启动项和头像文件选择器。
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
        UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::GetActiveWindow},
    },
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Taskly");

fn command(path: &Path) -> Vec<u16> {
    let mut text = OsString::from("\"");
    text.push(path);
    text.push("\"");
    text.encode_wide().chain([0]).collect()
}

// 仅在打开设置时读取；不把系统开关写进随任务一起备份的 JSON。
pub fn startup() -> io::Result<bool> {
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: 字符串均以 NUL 结尾，bytes 是可写缓冲区的字节数。
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_SUCCESS => {
            buf.truncate(bytes as usize / 2);
            if buf != command(&std::env::current_exe()?) {
                return Err(io::Error::other(
                    "同名启动项指向其他程序，请先检查系统启动项",
                ));
            }
            Ok(true)
        }
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

pub fn set_startup(enabled: bool) -> io::Result<()> {
    if startup()? == enabled {
        return Ok(());
    }
    let cmd = command(&std::env::current_exe()?);
    // SAFETY: 只修改当前用户的 Taskly 值，cmd 在同步调用期间有效且包含终止符。
    let code = unsafe {
        if enabled {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ,
                cmd.as_ptr().cast(),
                (cmd.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

pub fn choose_photo() -> io::Result<Option<PathBuf>> {
    let mut buf = vec![0u16; 32768];
    // SAFETY: 同步调用；过滤器双 NUL 结尾，路径缓冲区长度以 UTF-16 单元计。
    unsafe {
        let mut dialog = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: GetActiveWindow(),
            lpstrTitle: w!("选择头像"),
            lpstrFilter: w!("图片 (PNG、JPEG)\0*.png;*.jpg;*.jpeg\0"),
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as u32,
            Flags: OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR
                | OFN_HIDEREADONLY
                | OFN_EXPLORER,
            ..Default::default()
        };
        if GetOpenFileNameW(&mut dialog) == 0 {
            return match CommDlgExtendedError() {
                0 => Ok(None),
                code => Err(io::Error::other(format!("无法打开图片选择器 ({code})"))),
            };
        }
    }
    let len = buf.iter().position(|&ch| ch == 0).unwrap_or(buf.len());
    Ok(Some(OsString::from_wide(&buf[..len]).into()))
}

#[test]
fn startup_path_is_quoted_and_terminated() {
    let cmd = command(Path::new(r"C:\我的 应用\taskly.exe"));
    assert_eq!(
        String::from_utf16(&cmd).unwrap(),
        "\"C:\\我的 应用\\taskly.exe\"\0"
    );
}
