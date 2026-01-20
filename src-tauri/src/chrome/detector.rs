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

#[cfg(target_os = "macos")]
fn detect_chrome_macos() -> Option<PathBuf> {
    let paths = [
        PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
    ];

    // Also check user's Applications folder
    if let Some(home) = dirs::home_dir() {
        let user_chrome = home.join("Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
        if user_chrome.exists() {
            return Some(user_chrome);
        }
    }

    paths.into_iter().find(|p| p.exists())
}

#[cfg(target_os = "windows")]
fn detect_chrome_windows() -> Option<PathBuf> {
    let paths = [
        // 64-bit Chrome
        PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        // 32-bit Chrome
        PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
    ];

    // Check user installation
    if let Some(local_app_data) = dirs::data_local_dir() {
        let user_chrome = local_app_data.join(r"Google\Chrome\Application\chrome.exe");
        if user_chrome.exists() {
            return Some(user_chrome);
        }
    }

    paths.into_iter().find(|p| p.exists())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_chrome() {
        // This test just verifies the function doesn't panic
        let _ = detect_chrome();
    }
}
