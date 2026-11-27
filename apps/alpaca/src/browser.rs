//! Open a URL in the user's browser without blocking the caller.

use std::process::{Command, Stdio};

/// Try BROWSER first (useful for tests and minimal desktops), then xdg-open,
/// then gio. The child is reaped on a helper thread so the caller can continue
/// to the loopback callback immediately.
pub fn open(url: &str) -> Result<(), String> {
    let mut attempts: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(browser) = std::env::var_os("BROWSER") {
        attempts.push((browser.to_string_lossy().into_owned(), Vec::new()));
    }
    attempts.push(("xdg-open".to_string(), Vec::new()));
    attempts.push(("gio".to_string(), vec!["open".to_string()]));

    let mut errors = Vec::new();
    for (program, args) in attempts {
        match Command::new(&program)
            .args(&args)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(());
            }
            Err(error) => errors.push(format!("{program}: {error}")),
        }
    }
    Err(errors.join("; "))
}
