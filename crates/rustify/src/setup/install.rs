use crate::i18n::{tf, tr};
use crate::updater::{put_back, version_newer, CURRENT_VERSION};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{Interface, GUID, HSTRING},
    Win32::{System::Com::*, UI::Shell::*},
};
use windows_registry::{Transaction, CURRENT_USER};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustify";
/// Whether Setup created the folder. One that was there before stays after an uninstall.
const OWN_FOLDER: &str = "CreatedFolder";
const TRAILER: &[u8; 16] = b"Rustify.Setup.v1";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn is_setup(file: &mut File) -> io::Result<bool> {
    let mut tail = [0; TRAILER.len()];
    file.seek(SeekFrom::End(-(tail.len() as i64)))?;
    file.read_exact(&mut tail)?;
    Ok(&tail == TRAILER)
}

fn copy_payload(source: &Path, dest: &Path) -> Result<()> {
    let mut input = File::open(source)?;
    let mut size = input.metadata()?.len();
    if is_setup(&mut input)? {
        size -= TRAILER.len() as u64;
    }
    input.rewind()?;
    let mut output = File::create_new(dest)?;
    if io::copy(&mut input.take(size), &mut output)? != size {
        return Err(tr("Incomplete installer. Download Rustify again.").into());
    }
    output.sync_all()?;
    Ok(())
}

fn folder(id: &GUID) -> Result<PathBuf> {
    unsafe {
        let ptr = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = ptr.to_string();
        CoTaskMemFree(Some(ptr.0.cast()));
        Ok(path?.into())
    }
}

pub fn registered() -> Option<PathBuf> {
    let key = CURRENT_USER.open(KEY).ok()?;
    Some(PathBuf::from(key.get_string("InstallLocation").ok()?).join("Rustify.exe"))
}

// Shell links expand DOS short names. The target itself may already have
// been moved aside during uninstall, so resolve only the directory.
pub(crate) fn same_target(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    let (Some(left), Some(right)) = (a.file_name(), b.file_name()) else {
        return false;
    };
    left.eq_ignore_ascii_case(right)
        && a.parent()
            .and_then(|p| p.canonicalize().ok())
            .is_some_and(|p| b.parent().and_then(|d| d.canonicalize().ok()) == Some(p))
}

pub fn installed(exe: &Path) -> bool {
    registered().is_some_and(|target| same_target(&target, exe))
}

pub fn downloads_dir() -> Option<PathBuf> {
    folder(&FOLDERID_Downloads).ok()
}

pub fn default_dir() -> PathBuf {
    folder(&FOLDERID_LocalAppData)
        .unwrap_or_else(|_| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()))
        .join(r"Programs\Rustify")
}

pub fn sync_version(exe: &Path) -> bool {
    if !installed(exe) {
        return false;
    }
    if let Ok(key) = CURRENT_USER.options().read().write().open(KEY) {
        if key.get_string("DisplayVersion").ok().as_deref() != Some(CURRENT_VERSION) {
            let _ = key.set_string("DisplayVersion", CURRENT_VERSION);
            if let Ok(info) = exe.metadata() {
                let _ = key.set_u32("EstimatedSize", info.len().div_ceil(1024) as u32);
            }
        }
    }
    true
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn apartment() -> Result<Apartment> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    Ok(Apartment)
}

fn link_target(path: &Path) -> Result<PathBuf> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
        let mut buf = [0; 32768];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
        let len = buf.iter().position(|&n| n == 0).unwrap_or(buf.len());
        Ok(String::from_utf16(&buf[..len])?.into())
    }
}

/// Shortcuts to this copy, and its line among the installed apps, get the icon in `file`, or the one of the
/// program. One that somebody has given another icon by hand keeps it. Ours are in `own`.
pub fn show_icon(exe: &Path, own: &Path, file: Option<&Path>) -> Result<()> {
    let _apt = apartment()?;
    let pinned = folder(&FOLDERID_RoamingAppData).map(|p| p.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"));
    for dir in [folder(&FOLDERID_Programs), folder(&FOLDERID_Desktop), pinned].into_iter().flatten() {
        for link in fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()) {
            if link.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                let _ = dress(&link, exe, own, file);
            }
        }
    }
    if installed(exe) {
        let icon = format!("\"{}\",0", file.unwrap_or(exe).display());
        let key = CURRENT_USER.options().read().write().open(KEY)?;
        if key.get_string("DisplayIcon").ok().as_deref() != Some(&icon) {
            key.set_string("DisplayIcon", icon)?;
        }
    }
    Ok(())
}

/// [`show_icon`] for one shortcut. Returns whether it was changed.
fn dress(path: &Path, exe: &Path, own: &Path, file: Option<&Path>) -> Result<bool> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let stored: IPersistFile = link.cast()?;
        let name = HSTRING::from(path.as_os_str());
        stored.Load(&name, STGM_READWRITE)?;
        let text = |buf: &[u16]| -> Result<PathBuf> { Ok(String::from_utf16(&buf[..buf.iter().position(|&n| n == 0).unwrap_or(buf.len())])?.into()) };
        let mut buf = [0; 32768];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
        if !same_target(&text(&buf)?, exe) {
            return Ok(false);
        }
        let mut index = 0;
        buf[0] = 0;
        link.GetIconLocation(&mut buf, &mut index)?;
        let now = text(&buf)?;
        let usual = now.as_os_str().is_empty() || same_target(&now, exe);
        if index != 0 || !usual && now.parent() != Some(own) || file.map_or(usual, |f| f == now) {
            return Ok(false);
        }
        link.SetIconLocation(&HSTRING::from(file.unwrap_or(exe).as_os_str()), 0)?;
        stored.Save(&name, true)?;
        SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(name.as_ptr().cast()), None);
        Ok(true)
    }
}

/// Takes the shortcut of a copy that is gone out of the way, and returns it for a failed setup.
fn take_dead_link(path: &Path) -> Result<Option<Vec<u8>>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    let target = link_target(path)?;
    if target.exists() || !target.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Rustify.exe")) {
        return Ok(None);
    }
    let link = fs::read(path)?;
    fs::remove_file(path)?;
    Ok(Some(link))
}

fn shortcut(path: &Path, exe: &Path, create: bool) -> Result<bool> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        let name = HSTRING::from(path.as_os_str());
        if path.try_exists()? {
            let ours = same_target(&link_target(path)?, exe);
            if create && !ours {
                return Err(
                    tr("A different Rustify shortcut already exists. Rename it first.").into(),
                );
            }
            if !create && ours {
                fs::remove_file(path)?;
            }
            return Ok(false);
        }
        if create {
            let target = HSTRING::from(exe.as_os_str());
            link.SetPath(&target)?;
            link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap().as_os_str()))?;
            link.SetIconLocation(&target, 0)?;
            file.Save(&name, true)?;
        }
        Ok(create)
    }
}

/// A program that an uninstall could not delete, because something held it for too long.
fn is_retired(file: &fs::DirEntry) -> bool {
    let name = file.file_name();
    let id = name.to_str().and_then(|n| n.strip_suffix(".uninstall"));
    id.is_some_and(|id| uuid::Uuid::try_parse(id).is_ok())
}
/// Whether there is nothing in a folder that belongs to somebody else.
fn is_free(dir: &Path) -> io::Result<bool> {
    for file in fs::read_dir(dir)? {
        if !is_retired(&file?) {
            return Ok(false);
        }
    }
    Ok(true)
}

struct Locations {
    key: String,
    menu: PathBuf,
    desktop: Option<PathBuf>,
}

impl Locations {
    fn user(desktop: bool) -> Result<Self> {
        Ok(Self {
            key: KEY.into(),
            menu: folder(&FOLDERID_Programs)?.join("Rustify.lnk"),
            desktop: desktop
                .then(|| folder(&FOLDERID_Desktop))
                .transpose()?
                .map(|p| p.join("Rustify.lnk")),
        })
    }

    fn install(&self, source: &Path, dir: &Path) -> Result<()> {
        let _apt = apartment()?;
        let exe = dir.join("Rustify.exe");
        let txn = Transaction::new()?;
        let key = CURRENT_USER
            .options()
            .read()
            .write()
            .create()
            .transaction(&txn)
            .open(&self.key)?;
        let registered = key.get_string("InstallLocation").ok();
        // Its drive or folder is gone: nothing there can be replaced or uninstalled.
        let lost = registered.as_ref().is_some_and(|old| Path::new(old) != dir && !Path::new(old).is_dir());
        let previous = registered.filter(|_| !lost);
        if let Some(old) = &previous {
            if Path::new(old) != dir {
                return Err(tr("Uninstall the existing copy before changing folders.").into());
            }
            if key
                .get_string("DisplayVersion")
                .is_ok_and(|v| version_newer(&v, CURRENT_VERSION))
            {
                return Err(tr("A newer version is installed. Download the latest Setup.").into());
            }
        }
        let fresh = !dir.try_exists()?;
        if !fresh && previous.is_none() && !is_free(dir)? {
            return Err(tr("Choose an empty folder or create a new one.").into());
        }
        for file in fs::read_dir(dir).into_iter().flatten().flatten().filter(is_retired) {
            let _ = fs::remove_file(file.path());
        }
        super::drives::check_space(dir, source.metadata()?.len())?;
        fs::create_dir_all(dir)?;
        let stage = dir.join(format!("{}.tmp", uuid::Uuid::new_v4()));
        let backup = dir.join(format!("Rustify.exe.{}.previous", uuid::Uuid::new_v4()));
        let mut saved = false;
        let mut placed = false;
        let mut created = Vec::new();
        let mut result = (|| -> Result<()> {
            copy_payload(source, &stage)?;
            if previous.is_some() && exe.try_exists()? {
                crate::instance::close_running(Some(&exe))
                    .map_err(|error| io::Error::other(error))?;
                fs::rename(&exe, &backup)?;
                saved = true;
            }
            fs::rename(&stage, &exe)?;
            placed = true;
            for link in std::iter::once(&self.menu).chain(self.desktop.iter()) {
                if let Some(old) = if lost { take_dead_link(link)? } else { None } {
                    created.push((link, Some(old)));
                    shortcut(link, &exe, true)?;
                } else if shortcut(link, &exe, true)? {
                    created.push((link, None));
                }
            }
            key.set_string("DisplayName", "Rustify")?;
            key.set_string("Publisher", "Rustify")?;
            key.set_string("DisplayVersion", CURRENT_VERSION)?;
            key.set_string("InstallLocation", dir.to_string_lossy())?;
            key.set_string("DisplayIcon", format!("\"{}\",0", exe.display()))?;
            key.set_string(
                "UninstallString",
                format!("\"{}\" --uninstall", exe.display()),
            )?;
            key.set_u32("EstimatedSize", exe.metadata()?.len().div_ceil(1024) as u32)?;
            key.set_u32("NoModify", 1)?;
            key.set_u32("NoRepair", 1)?;
            key.set_u32("DesktopShortcut", self.desktop.is_some() as u32)?;
            if previous.is_none() {
                key.set_u32(OWN_FOLDER, fresh as u32)?;
            }
            drop(key);
            txn.commit()?;
            Ok(())
        })();
        if let Err(e) = &result {
            let error = e.to_string();
            for (link, old) in created {
                let _ = match old {
                    Some(old) => fs::write(link, old),
                    None => fs::remove_file(link),
                };
            }
            let _ = fs::remove_file(stage);
            if placed {
                let _ = fs::remove_file(&exe);
            }
            if saved {
                if let Err(lost) = put_back(&backup, &exe) {
                    result = Err(format!("{error}. {lost}").into())
                }
            }
            if fresh {
                let _ = fs::remove_dir(dir);
            }
        } else if saved {
            let _ = fs::remove_file(backup);
        }
        result
    }
}

pub fn desktop_selected() -> bool {
    CURRENT_USER
        .open(KEY)
        .and_then(|k| k.get_u32("DesktopShortcut"))
        .unwrap_or(1)
        != 0
}

pub fn install(dir: &Path, desktop: bool) -> std::result::Result<(), String> {
    if !dir.is_absolute() || dir.file_name().is_none() || dir.to_string_lossy().contains('"') {
        return Err(tr("Enter a full folder path, including the drive.").into());
    }
    let result = (|| -> Result<()> {
        let source = std::env::current_exe()?;
        // Keep notices available for a reinstall even if the user deleted an earlier export.
        rustify_core::licensing::export(&rustify_core::licensing::directory())?;
        let dir = std::path::absolute(dir)?;
        let old_link = !desktop && desktop_selected() && registered().is_some();
        Locations::user(desktop)?.install(&source, &dir)?;
        crate::instance::close_running(None).map_err(|error| {
            tf(
                "Rustify is installed. Close the open app and start Rustify again. {error}",
                &[("error", &error.to_string())],
            )
        })?;
        if old_link {
            if let (Ok(_apt), Ok(folder)) = (apartment(), folder(&FOLDERID_Desktop)) {
                let _ = shortcut(&folder.join("Rustify.lnk"), &dir.join("Rustify.exe"), false);
            }
        }
        Ok(())
    })();
    result.map_err(|e| {
        if e.downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
        {
            tr("Access denied. Choose a writable folder in your profile.").into()
        } else {
            e.to_string()
        }
    })
}

pub fn uninstall() -> std::result::Result<(), String> {
    remove_installed().map_err(|e| e.to_string())
}

fn remove_installed() -> Result<()> {
    let _apt = apartment()?;
    let exe = std::env::current_exe()?;
    if !installed(&exe) {
        return Err(tr("This copy is not the installed version.").into());
    }
    // Setup may have failed to remove a shortcut on the desktop that is no longer wanted, so look
    // there in any case. Only one that starts this copy is removed.
    let locations = Locations::user(true).or_else(|_| Locations::user(false))?;
    // Copies installed before this was noted keep the old behavior.
    let own_folder = CURRENT_USER.open(KEY).and_then(|k| k.get_u32(OWN_FOLDER)).unwrap_or(1) != 0;
    let helper = folder(&FOLDERID_System)?.join(r"WindowsPowerShell\v1.0\powershell.exe");
    let retired = exe.with_file_name(format!("{}.uninstall", uuid::Uuid::new_v4()));
    // An open player would keep the file for as long as it runs.
    crate::instance::close_running(Some(&exe)).map_err(io::Error::other)?;
    fs::rename(&exe, &retired)?;
    // The running image stays locked until this window exits. Pass paths as
    // data, and remove only our renamed image and the directory Setup made, if it is empty now.
    let cleanup = Command::new(helper)
        .args(["-NoProfile", "-NonInteractive", "-Command", r#"
            Wait-Process -Id $env:RUSTIFY_PARENT -ErrorAction SilentlyContinue
            for ($i=0; $i -lt 200; $i++) {
                try { [IO.File]::Delete($env:RUSTIFY_RETIRED); break } catch { Start-Sleep -Milliseconds ([Math]::Min(200 + 50 * $i, 3000)) }
            }
            if ($env:RUSTIFY_OWN_FOLDER -eq '1') {
                try { [IO.Directory]::Delete([IO.Path]::GetDirectoryName($env:RUSTIFY_RETIRED), $false) } catch {}
            }
        "#])
        .env("RUSTIFY_PARENT", std::process::id().to_string())
        .env("RUSTIFY_RETIRED", &retired)
        .env("RUSTIFY_OWN_FOLDER", if own_folder { "1" } else { "0" })
        .current_dir(std::env::temp_dir())
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .spawn();
    if let Err(e) = cleanup {
        fs::rename(retired, exe)?;
        return Err(e.into());
    }
    if let Err(e) = CURRENT_USER.remove_tree(KEY) {
        fs::rename(retired, exe)?;
        return Err(e.into());
    }
    // Only now, as nothing is taken back any more. Windows passes over an entry without a program.
    let _ = crate::autostart::clear_for(&exe);
    for path in std::iter::once(&locations.menu).chain(locations.desktop.iter()) {
        let _ = shortcut(path, &exe, false);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_repairs_and_rolls_back_without_overwriting_other_files() -> Result<()> {
        let id = uuid::Uuid::new_v4();
        let tmp = std::env::temp_dir().join(format!("Rustify test {id}"));
        let dir = tmp.join("Музыка & Rustify");
        let exe = dir.join("Rustify.exe");
        fs::create_dir_all(&dir)?;
        let setup = tmp.join("Renamed.exe");
        let payload = b"Portable test file, no trailer";
        fs::write(&setup, [payload.as_slice(), TRAILER].concat())?;
        let mut locations = Locations {
            key: format!(r"Software\RustifyTest-{id}"),
            menu: tmp.join("Start.lnk"),
            desktop: None,
        };
        let desktop = tmp.join("Desktop.lnk");
        let result = (|| -> Result<()> {
            fs::write(&exe, "unrelated")?;
            let retired = dir.join(format!("{}.uninstall", uuid::Uuid::new_v4()));
            fs::write(&retired, "left by an uninstall")?;
            assert!(locations.install(&setup, &dir).is_err());
            assert_eq!(fs::read(&exe)?, b"unrelated");
            assert!(retired.exists(), "nothing is deleted in a folder that is not taken");
            fs::remove_file(&exe)?;
            locations.install(&setup, &dir)?;
            assert!(!retired.exists());
            assert_eq!(fs::read(&exe)?, payload);
            assert!(locations.menu.is_file() && !desktop.exists());
            let key = CURRENT_USER.open(&locations.key)?;
            assert_eq!(key.get_string("DisplayVersion")?, CURRENT_VERSION);
            assert_eq!(key.get_u32(OWN_FOLDER)?, 0, "the folder was there before");
            assert_eq!(
                key.get_string("UninstallString")?,
                format!("\"{}\" --uninstall", exe.display())
            );
            drop(key);
            locations.desktop = Some(desktop.clone());
            fs::write(&desktop, "foreign shortcut")?;
            fs::write(&exe, "old version")?;
            assert!(locations.install(&setup, &dir).is_err());
            assert_eq!(fs::read(&desktop)?, b"foreign shortcut");
            assert_eq!(fs::read(&exe)?, b"old version");
            fs::remove_file(&desktop)?;
            fs::write(&setup, payload)?;
            locations.install(&setup, &dir)?;
            assert_eq!(fs::read(&exe)?, payload);
            assert_eq!(CURRENT_USER.open(&locations.key)?.get_u32(OWN_FOLDER)?, 0, "a repair does not claim it");
            assert!(desktop.is_file());
            {
                let _apt = apartment()?;
                shortcut(&desktop, &setup, false)?;
                assert!(desktop.exists());
            }

            // Another folder is refused, until the drive with the old copy is gone.
            let moved = tmp.join("Moved");
            assert!(locations.install(&setup, &moved).is_err());
            assert!(!moved.exists());
            fs::rename(&dir, tmp.join("Unplugged"))?;
            let before = fs::read(&locations.menu)?;
            fs::write(&desktop, "foreign shortcut")?;
            assert!(locations.install(&setup, &moved).is_err());
            assert_eq!(fs::read(&locations.menu)?, before, "a failed setup changes nothing");
            assert_eq!(fs::read(&desktop)?, b"foreign shortcut");
            fs::remove_file(&desktop)?;
            locations.install(&setup, &moved)?;
            let exe = moved.join("Rustify.exe");
            assert_eq!(fs::read(&exe)?, payload);
            assert_eq!(CURRENT_USER.open(&locations.key)?.get_u32(OWN_FOLDER)?, 1);
            assert_eq!(fs::read(tmp.join("Unplugged").join("Rustify.exe"))?, payload, "the old copy is left alone");
            let _apt = apartment()?;
            assert!(same_target(&link_target(&locations.menu)?, &exe));
            // Another icon, and back. One from elsewhere stays, and so does the shortcut of another copy.
            let own = tmp.join("icons");
            let [dark, silver] = ["dark.ico", "silver.ico"].map(|name| own.join(name));
            let dress = |link: &Path, file| dress(link, &exe, &own, file);
            for (file, changes) in [(None, false), (Some(dark.as_path()), true), (Some(&dark), false), (Some(&silver), true), (None, true), (None, false)] {
                assert_eq!(dress(&locations.menu, file)?, changes, "{file:?}");
            }
            let other = tmp.join("Other.lnk");
            shortcut(&other, &setup, true)?;
            assert!(!dress(&other, Some(&dark))?);
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&HSTRING::from(exe.as_os_str()))?;
                link.SetIconLocation(&HSTRING::from(tmp.join("my own.ico").as_os_str()), 0)?;
                link.cast::<IPersistFile>()?.Save(&HSTRING::from(other.as_os_str()), true)?;
            }
            assert!(!dress(&other, Some(&dark))? && !dress(&other, None)?);
            assert!(same_target(&link_target(&locations.menu)?, &exe), "it still starts the program");
            shortcut(&desktop, &exe, false)?;
            shortcut(&locations.menu, &exe, false)?;
            assert!(!desktop.exists() && !locations.menu.exists());
            Ok(())
        })();
        let _ = CURRENT_USER.remove_tree(&locations.key);
        fs::remove_dir_all(tmp)?;
        result
    }
}
