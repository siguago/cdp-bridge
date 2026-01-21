use std::path::PathBuf;

/// Detect Chrome installation path
pub fn detect_chrome() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        detect_chrome_macos()
    }

    #[cfg(target_os = "windows")]
    {
        detect_chrome_windows()
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        detect_chrome_linux()
    }
}

/// Detect any Chromium-based browser (Chrome, Edge, Chromium)
#[allow(dead_code)] // Reserved for future use
pub fn detect_chromium_browser() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        detect_chromium_macos()
    }

    #[cfg(target_os = "windows")]
    {
        detect_chromium_windows()
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        detect_chromium_linux()
    }
}

#[cfg(target_os = "macos")]
fn detect_chrome_macos() -> Option<PathBuf> {
    let paths = [
        PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
    ];

    // Also check user's Applications folder
    if let Some(home) = dirs::home_dir() {
        let user_chrome = home
            .join("Applications")
            .join("Google Chrome.app")
            .join("Contents")
            .join("MacOS")
            .join("Google Chrome");
        if user_chrome.exists() {
            return Some(user_chrome);
        }
    }

    paths.into_iter().find(|p| p.exists())
}

#[cfg(target_os = "macos")]
fn detect_chromium_macos() -> Option<PathBuf> {
    let paths = [
        PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
        PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
        PathBuf::from("/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
    ];

    // Also check user's Applications folder
    if let Some(home) = dirs::home_dir() {
        let user_apps = home.join("Applications");
        let user_paths = [
            user_apps.join("Google Chrome.app").join("Contents").join("MacOS").join("Google Chrome"),
            user_apps.join("Microsoft Edge.app").join("Contents").join("MacOS").join("Microsoft Edge"),
            user_apps.join("Chromium.app").join("Contents").join("MacOS").join("Chromium"),
        ];
        for path in user_paths {
            if path.exists() {
                return Some(path);
            }
        }
    }

    paths.into_iter().find(|p| p.exists())
}

#[cfg(target_os = "windows")]
fn detect_chrome_windows() -> Option<PathBuf> {
    // 1. Try Windows Registry first (most reliable)
    if let Some(path) = detect_from_registry("chrome.exe") {
        return Some(path);
    }

    // 2. Check standard installation paths
    let paths = [
        // 64-bit Chrome
        PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        // 32-bit Chrome
        PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
    ];

    // 3. Check user installation in LocalAppData
    if let Some(local_app_data) = dirs::data_local_dir() {
        let user_chrome = local_app_data
            .join("Google")
            .join("Chrome")
            .join("Application")
            .join("chrome.exe");
        if user_chrome.exists() {
            return Some(user_chrome);
        }
    }

    paths.into_iter().find(|p| p.exists())
}

#[cfg(target_os = "windows")]
fn detect_chromium_windows() -> Option<PathBuf> {
    // Browser list with registry keys
    let browsers = [
        ("chrome.exe", vec![
            (r"C:\Program Files\Google\Chrome\Application\chrome.exe", false),
            (r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe", false),
            ("Google\\Chrome\\Application\\chrome.exe", true), // relative to LocalAppData
        ]),
        ("msedge.exe", vec![
            (r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", false),
            (r"C:\Program Files\Microsoft\Edge\Application\msedge.exe", false),
        ]),
        ("chromium.exe", vec![
            (r"C:\Program Files\Chromium\Application\chrome.exe", false),
            ("Chromium\\Application\\chrome.exe", true),
        ]),
        ("brave.exe", vec![
            (r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe", false),
            (r"C:\Program Files (x86)\BraveSoftware\Brave-Browser\Application\brave.exe", false),
        ]),
    ];

    for (registry_key, fallback_paths) in browsers {
        // Try registry first
        if let Some(path) = detect_from_registry(registry_key) {
            return Some(path);
        }

        // Try fallback paths
        let local_app_data = dirs::data_local_dir();
        for (path_str, is_relative) in fallback_paths {
            let path = if is_relative {
                if let Some(ref base) = local_app_data {
                    base.join(path_str)
                } else {
                    continue;
                }
            } else {
                PathBuf::from(path_str)
            };

            if path.exists() {
                return Some(path);
            }
        }
    }

    None
}

/// Query Windows Registry for browser executable path
#[cfg(target_os = "windows")]
fn detect_from_registry(exe_name: &str) -> Option<PathBuf> {
    use winreg::enums::*;
    use winreg::RegKey;

    let app_paths_key = format!(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{}",
        exe_name
    );

    // Try HKEY_LOCAL_MACHINE first (system-wide installation)
    if let Ok(hklm) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(&app_paths_key) {
        if let Ok(path) = hklm.get_value::<String, _>("") {
            let path_buf = PathBuf::from(&path);
            if path_buf.exists() {
                tracing::debug!("Found {} in HKLM registry: {:?}", exe_name, path_buf);
                return Some(path_buf);
            }
        }
    }

    // Try HKEY_CURRENT_USER (user installation)
    if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(&app_paths_key) {
        if let Ok(path) = hkcu.get_value::<String, _>("") {
            let path_buf = PathBuf::from(&path);
            if path_buf.exists() {
                tracing::debug!("Found {} in HKCU registry: {:?}", exe_name, path_buf);
                return Some(path_buf);
            }
        }
    }

    None
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn detect_chrome_linux() -> Option<PathBuf> {
    let paths = [
        PathBuf::from("/usr/bin/google-chrome"),
        PathBuf::from("/usr/bin/google-chrome-stable"),
        PathBuf::from("/usr/bin/chromium"),
        PathBuf::from("/usr/bin/chromium-browser"),
    ];

    paths.into_iter().find(|p| p.exists())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn detect_chromium_linux() -> Option<PathBuf> {
    let paths = [
        PathBuf::from("/usr/bin/google-chrome"),
        PathBuf::from("/usr/bin/google-chrome-stable"),
        PathBuf::from("/usr/bin/microsoft-edge"),
        PathBuf::from("/usr/bin/microsoft-edge-stable"),
        PathBuf::from("/usr/bin/chromium"),
        PathBuf::from("/usr/bin/chromium-browser"),
        PathBuf::from("/usr/bin/brave-browser"),
    ];

    paths.into_iter().find(|p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_chrome() {
        // This test just verifies the function doesn't panic
        let _ = detect_chrome();
    }
}
