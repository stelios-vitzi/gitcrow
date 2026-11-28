//! "Open in VijiGit" in the platform file manager, for the current user only:
//! - Windows: Explorer verbs on folders and folder backgrounds (`HKCU\Software\Classes`).
//! - macOS: a Finder Quick Action in `~/Library/Services`.
//! - Linux: a desktop entry for `inode/directory`, so file managers offer "Open With".
//!
//! Each entry runs this executable with the folder path; the single-instance handoff
//! turns that into a tab in the running window.
use crate::model::{AppError, Result};
use std::path::{Path, PathBuf};

pub const MENU_LABEL: &str = "Open in VijiGit";

fn executable() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.canonicalize().unwrap_or(exe))
}

/// Whether the entry is installed and still points at this executable.
pub fn enabled() -> bool {
    let Ok(exe) = executable() else { return false };
    platform::installed(&exe)
}

pub fn set_enabled(enable: bool) -> Result<()> {
    if enable {
        platform::install(&executable()?)
    } else {
        platform::remove()
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows_sys::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW,
        },
    };

    /// Folder icons in Explorer, and the background of an open folder window.
    const KEYS: [&str; 2] = [
        r"Software\Classes\Directory\shell\VijiGit",
        r"Software\Classes\Directory\Background\shell\VijiGit",
    ];

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn command(exe: &Path) -> String {
        format!("\"{}\" \"%V\"", exe.display())
    }

    fn set(key: &str, name: Option<&str>, value: &str) -> Result<()> {
        let mut handle: HKEY = std::ptr::null_mut();
        let path = wide(key);
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                std::ptr::null(),
                &mut handle,
                std::ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(AppError::new(
                "shell",
                format!("Could not create {key} (error {status})."),
            ));
        }
        let data = wide(value);
        let name = name.map(wide);
        let status = unsafe {
            RegSetValueExW(
                handle,
                name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr()),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        unsafe { RegCloseKey(handle) };
        if status != ERROR_SUCCESS {
            return Err(AppError::new(
                "shell",
                format!("Could not write {key} (error {status})."),
            ));
        }
        Ok(())
    }

    fn get(key: &str) -> Option<String> {
        let path = wide(key);
        let mut buffer = vec![0u16; 2048];
        let mut size = (buffer.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                std::ptr::null(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        buffer.truncate((size as usize / 2).saturating_sub(1));
        Some(String::from_utf16_lossy(&buffer))
    }

    pub fn installed(exe: &Path) -> bool {
        let expected = command(exe);
        KEYS.iter()
            .all(|key| get(&format!(r"{key}\command")).is_some_and(|c| c.eq_ignore_ascii_case(&expected)))
    }

    pub fn install(exe: &Path) -> Result<()> {
        let icon = format!("\"{}\",0", exe.display());
        for key in KEYS {
            set(key, None, MENU_LABEL)?;
            set(key, Some("Icon"), &icon)?;
            set(&format!(r"{key}\command"), None, &command(exe))?;
        }
        Ok(())
    }

    pub fn remove() -> Result<()> {
        for key in KEYS {
            let path = wide(key);
            let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, path.as_ptr()) };
            // ERROR_FILE_NOT_FOUND: already gone.
            if status != ERROR_SUCCESS && status != 2 {
                return Err(AppError::new(
                    "shell",
                    format!("Could not remove {key} (error {status})."),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    fn bundle() -> Result<PathBuf> {
        let home = dirs::home_dir().ok_or_else(|| AppError::new("shell", "No home folder."))?;
        Ok(home.join("Library/Services").join(format!("{MENU_LABEL}.workflow")))
    }

    fn script(exe: &Path) -> String {
        let quoted = exe.display().to_string().replace('\'', r"'\''");
        format!("for f in \"$@\"; do\n  '{quoted}' \"$f\" >/dev/null 2>&1 &\ndone")
    }

    fn escape(text: &str) -> String {
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    }

    pub fn installed(exe: &Path) -> bool {
        bundle()
            .ok()
            .and_then(|b| std::fs::read_to_string(b.join("Contents/document.wflow")).ok())
            .is_some_and(|doc| doc.contains(&escape(&script(exe))))
    }

    pub fn install(exe: &Path) -> Result<()> {
        let contents = bundle()?.join("Contents");
        std::fs::create_dir_all(&contents)?;
        std::fs::write(contents.join("Info.plist"), INFO.replace("{label}", MENU_LABEL))?;
        std::fs::write(
            contents.join("document.wflow"),
            DOCUMENT.replace("{script}", &escape(&script(exe))),
        )?;
        // Ask the services menu to pick up the new Quick Action.
        let _ = std::process::Command::new("/System/Library/CoreServices/pbs")
            .arg("-update")
            .status();
        Ok(())
    }

    pub fn remove() -> Result<()> {
        let bundle = bundle()?;
        if bundle.exists() {
            std::fs::remove_dir_all(bundle)?;
        }
        Ok(())
    }

    const INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>NSServices</key>
	<array>
		<dict>
			<key>NSMenuItem</key>
			<dict>
				<key>default</key>
				<string>{label}</string>
			</dict>
			<key>NSMessage</key>
			<string>runWorkflowAsService</string>
			<key>NSRequiredContext</key>
			<dict>
				<key>NSApplicationIdentifier</key>
				<string>com.apple.finder</string>
			</dict>
			<key>NSSendFileTypes</key>
			<array>
				<string>public.folder</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
"#;

    const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AMApplicationBuild</key>
	<string>523</string>
	<key>AMApplicationVersion</key>
	<string>2.10</string>
	<key>AMDocumentVersion</key>
	<string>2</string>
	<key>actions</key>
	<array>
		<dict>
			<key>action</key>
			<dict>
				<key>AMAccepts</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Optional</key>
					<true/>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>AMActionVersion</key>
				<string>2.0.3</string>
				<key>AMApplication</key>
				<array>
					<string>Automator</string>
				</array>
				<key>AMParameterProperties</key>
				<dict>
					<key>COMMAND_STRING</key>
					<dict/>
					<key>CheckedForUserDefaultShell</key>
					<dict/>
					<key>inputMethod</key>
					<dict/>
					<key>shell</key>
					<dict/>
					<key>source</key>
					<dict/>
				</dict>
				<key>AMProvides</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>ActionBundlePath</key>
				<string>/System/Library/Automator/Run Shell Script.action</string>
				<key>ActionName</key>
				<string>Run Shell Script</string>
				<key>ActionParameters</key>
				<dict>
					<key>COMMAND_STRING</key>
					<string>{script}</string>
					<key>CheckedForUserDefaultShell</key>
					<true/>
					<key>inputMethod</key>
					<integer>1</integer>
					<key>shell</key>
					<string>/bin/bash</string>
					<key>source</key>
					<string></string>
				</dict>
				<key>BundleIdentifier</key>
				<string>com.apple.RunShellScript</string>
				<key>CFBundleVersion</key>
				<string>2.0.3</string>
				<key>CanShowSelectedItemsWhenRun</key>
				<false/>
				<key>CanShowWhenRun</key>
				<true/>
				<key>Category</key>
				<array>
					<string>AMCategoryUtilities</string>
				</array>
				<key>Class Name</key>
				<string>RunShellScriptAction</string>
				<key>InputUUID</key>
				<string>8F5C6A0E-6B1B-4C2E-9A57-1E1D1C0D7A01</string>
				<key>Keywords</key>
				<array>
					<string>Shell</string>
					<string>Script</string>
				</array>
				<key>OutputUUID</key>
				<string>8F5C6A0E-6B1B-4C2E-9A57-1E1D1C0D7A02</string>
				<key>UUID</key>
				<string>8F5C6A0E-6B1B-4C2E-9A57-1E1D1C0D7A03</string>
				<key>UnlocalizedApplications</key>
				<array>
					<string>Automator</string>
				</array>
				<key>arguments</key>
				<dict/>
				<key>isViewVisible</key>
				<integer>1</integer>
			</dict>
			<key>isViewVisible</key>
			<integer>1</integer>
		</dict>
	</array>
	<key>connectors</key>
	<dict/>
	<key>workflowMetaData</key>
	<dict>
		<key>applicationBundleIDsByPath</key>
		<dict/>
		<key>applicationPaths</key>
		<array/>
		<key>inputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject.folder</string>
		<key>outputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>presentationMode</key>
		<integer>15</integer>
		<key>processesInput</key>
		<false/>
		<key>serviceApplicationBundleID</key>
		<string>com.apple.finder</string>
		<key>serviceApplicationPath</key>
		<string>/System/Library/CoreServices/Finder.app</string>
		<key>serviceInputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject.folder</string>
		<key>serviceOutputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>serviceProcessesInput</key>
		<false/>
		<key>systemImageName</key>
		<string>NSActionTemplate</string>
		<key>useAutomaticInputType</key>
		<false/>
		<key>workflowTypeIdentifier</key>
		<string>com.apple.Automator.servicesMenu</string>
	</dict>
</dict>
</plist>
"#;
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use super::*;

    fn entry() -> Result<PathBuf> {
        let data = dirs::data_dir().ok_or_else(|| AppError::new("shell", "No data folder."))?;
        Ok(data.join("applications/dev.vijigit.open-folder.desktop"))
    }

    /// Desktop entry `Exec` quoting: the path in double quotes, with `"`, `` ` ``, `$`
    /// and `\` escaped.
    fn exec(exe: &Path) -> String {
        let mut quoted = String::new();
        for c in exe.display().to_string().chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                quoted.push('\\');
            }
            quoted.push(c);
        }
        format!("\"{quoted}\" %f")
    }

    pub fn installed(exe: &Path) -> bool {
        entry()
            .ok()
            .and_then(|e| std::fs::read_to_string(e).ok())
            .is_some_and(|text| text.contains(&format!("Exec={}", exec(exe))))
    }

    pub fn install(exe: &Path) -> Result<()> {
        let path = entry()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(
            &path,
            format!(
                "[Desktop Entry]\nType=Application\nName={MENU_LABEL}\nComment=Open this folder's repository\n\
                 Exec={}\nIcon=dev.vijigit.desktop\nMimeType=inode/directory;\nNoDisplay=true\nTerminal=false\n",
                exec(exe)
            ),
        )?;
        if let Some(dir) = path.parent() {
            let _ = std::process::Command::new("update-desktop-database").arg(dir).status();
        }
        Ok(())
    }

    pub fn remove() -> Result<()> {
        let path = entry()?;
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }
}

#[cfg(not(any(windows, unix)))]
mod platform {
    use super::*;
    pub fn installed(_: &Path) -> bool {
        false
    }
    pub fn install(_: &Path) -> Result<()> {
        Err(AppError::new("shell", "Not supported on this platform."))
    }
    pub fn remove() -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    /// Writes to the real per-user file manager configuration, so it only runs on request:
    /// `cargo test --lib shell -- --ignored`.
    #[test]
    #[ignore]
    fn installs_and_removes_the_entry() {
        assert!(!super::enabled());
        super::set_enabled(true).unwrap();
        assert!(super::enabled());
        super::set_enabled(false).unwrap();
        assert!(!super::enabled());
    }
}
