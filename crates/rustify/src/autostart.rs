//! The per-user Run command is the only persisted startup preference.
use std::{io, path::Path};
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Rustify";
const NORMAL: &str = "--autostart";
const MINIMIZED: &str = "--autostart-minimized";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Normal,
    Minimized,
}

impl Mode {
    pub fn from_arg(arg: Option<&str>) -> Self {
        match arg {
            Some(NORMAL) => Self::Normal,
            Some(MINIMIZED) => Self::Minimized,
            _ => Self::Off,
        }
    }

    pub fn current() -> io::Result<Self> {
        read(RUN, &std::env::current_exe()?)
    }

    pub fn apply(self) -> io::Result<()> {
        write(RUN, &std::env::current_exe()?, self)
    }
}

fn read(key: &str, exe: &Path) -> io::Result<Mode> {
    let value = match CURRENT_USER.open(key).and_then(|k| k.get_string(NAME)) {
        Ok(value) => value,
        Err(error) => {
            let error = io::Error::from(error);
            return if error.kind() == io::ErrorKind::NotFound {
                Ok(Mode::Off)
            } else {
                Err(error)
            };
        }
    };
    let Some((path, arg)) = value.strip_prefix('"').and_then(|s| s.split_once("\" ")) else {
        return Ok(Mode::Off);
    };
    if crate::setup::same_target(Path::new(path), exe) {
        Ok(Mode::from_arg(Some(arg)))
    } else {
        Ok(Mode::Off)
    }
}

fn write(key: &str, exe: &Path, mode: Mode) -> io::Result<()> {
    let arg = match mode {
        Mode::Off => {
            // An installed copy and a portable copy may coexist.
            if read(key, exe)? != Mode::Off {
                CURRENT_USER
                    .options()
                    .write()
                    .open(key)?
                    .remove_value(NAME)?;
            }
            return Ok(());
        }
        Mode::Normal => NORMAL,
        Mode::Minimized => MINIMIZED,
    };
    let path = exe.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let command = format!("\"{path}\" {arg}");
    if command.encode_utf16().count() > 260 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    CURRENT_USER.create(key)?.set_string(NAME, command)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_and_update_launches_are_not_autostart() {
        for arg in [
            None,
            Some("--replace-instance"),
            Some("--install"),
            Some("--uninstall"),
        ] {
            assert_eq!(Mode::from_arg(arg), Mode::Off);
        }
    }

    #[test]
    fn startup_round_trip() -> io::Result<()> {
        let key = format!(r"Software\RustifyTest-{}", uuid::Uuid::new_v4());
        let installed = Path::new(r"C:\Program Files\Rustify\Rustify.exe");
        let portable = Path::new(r"D:\Музыка и видео\Rustify portable.exe");
        assert_eq!(read(&key, installed)?, Mode::Off);
        write(&key, installed, Mode::Normal)?;
        assert_eq!(read(&key, installed)?, Mode::Normal);
        write(&key, portable, Mode::Minimized)?;
        write(&key, installed, Mode::Off)?;
        assert_eq!(read(&key, installed)?, Mode::Off);
        assert_eq!(read(&key, portable)?, Mode::Minimized);
        assert_eq!(
            CURRENT_USER.open(&key)?.get_string(NAME)?,
            r#""D:\Музыка и видео\Rustify portable.exe" --autostart-minimized"#
        );
        write(&key, portable, Mode::Off)?;
        write(&key, portable, Mode::Off)?;
        assert_eq!(read(&key, portable)?, Mode::Off);
        assert!(CURRENT_USER.open(&key)?.get_string(NAME).is_err());
        CURRENT_USER.remove_tree(key)?;
        Ok(())
    }
}
