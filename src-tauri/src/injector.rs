use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::thread;
use std::time::Duration;

pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Failed to access clipboard: {e}"))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|e| format!("Failed to write clipboard: {e}"))
}

pub fn trigger_paste() -> Result<(), String> {
    thread::sleep(Duration::from_millis(140));

    let mut enigo =
        Enigo::new(&Settings::default()).map_err(|e| format!("Input injector init failed: {e}"))?;

    #[cfg(target_os = "windows")]
    {
        enigo
            .key(Key::Control, Direction::Press)
            .map_err(|e| format!("Paste Ctrl press failed: {e}"))?;
        enigo
            .key(Key::Other(0x56), Direction::Click)
            .map_err(|e| format!("Paste V click failed: {e}"))?;
        enigo
            .key(Key::Control, Direction::Release)
            .map_err(|e| format!("Paste Ctrl release failed: {e}"))?;
    }

    #[cfg(target_os = "macos")]
    {
        enigo
            .key(Key::Meta, Direction::Press)
            .map_err(|e| format!("Paste Cmd press failed: {e}"))?;
        enigo
            .key(Key::Unicode('v'), Direction::Click)
            .map_err(|e| format!("Paste V click failed: {e}"))?;
        enigo
            .key(Key::Meta, Direction::Release)
            .map_err(|e| format!("Paste Cmd release failed: {e}"))?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        enigo
            .key(Key::Control, Direction::Press)
            .map_err(|e| format!("Paste Ctrl press failed: {e}"))?;
        enigo
            .key(Key::Unicode('v'), Direction::Click)
            .map_err(|e| format!("Paste V click failed: {e}"))?;
        enigo
            .key(Key::Control, Direction::Release)
            .map_err(|e| format!("Paste Ctrl release failed: {e}"))?;
    }

    Ok(())
}
