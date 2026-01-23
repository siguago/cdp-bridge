use std::path::PathBuf;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, Layer};

/// Initialize logging with both console and file output.
///
/// Log files are stored in the app's data directory:
/// - macOS: ~/Library/Application Support/com.cdp-bridge.app/logs/
/// - Windows: %APPDATA%/com.cdp-bridge.app/logs/
/// - Linux: ~/.local/share/com.cdp-bridge.app/logs/
///
/// Logs are rotated daily and kept for 7 days.
pub fn init_logging() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let log_dir = get_log_dir();

    // Ensure log directory exists
    if let Err(e) = std::fs::create_dir_all(&log_dir) {
        eprintln!("Failed to create log directory: {}", e);
        // Fall back to console-only logging
        init_console_only_logging();
        return None;
    }

    // Create daily rotating file appender
    let file_appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("cdp-bridge")
        .filename_suffix("log")
        .max_log_files(7)
        .build(&log_dir)
        .expect("Failed to create log file appender");

    // Make file appender non-blocking
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    // Create console layer
    let console_layer = tracing_subscriber::fmt::layer()
        .with_target(true)
        .with_thread_ids(false)
        .with_filter(get_env_filter());

    // Create file layer with more detailed output
    let file_layer = tracing_subscriber::fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_target(true)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true)
        .with_filter(get_env_filter());

    // Initialize subscriber with both layers
    tracing_subscriber::registry()
        .with(console_layer)
        .with(file_layer)
        .init();

    tracing::info!("Logging initialized, log directory: {}", log_dir.display());

    Some(guard)
}

/// Get the log directory path
pub fn get_log_dir() -> PathBuf {
    let app_data = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("com.cdp-bridge.app")
        .join("logs");
    app_data
}

/// Get environment filter for log levels
fn get_env_filter() -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::new(
        std::env::var("RUST_LOG").unwrap_or_else(|_| "cdp_bridge=debug,info".into()),
    )
}

/// Fallback console-only logging
fn init_console_only_logging() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_filter(get_env_filter()),
        )
        .init();
}
