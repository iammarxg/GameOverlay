//! Shortcuts written as text, such as "Ctrl+Shift+O".
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

/// Windows' numbers for the held keys and the main key.
pub fn parse(text: &str) -> Option<(u32, u32)> {
    let (mut held, mut key) = (0, None);
    for part in text.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" => held |= MOD_CONTROL,
            "shift" => held |= MOD_SHIFT,
            "alt" => held |= MOD_ALT,
            "win" => held |= MOD_WIN,
            other => {
                if key.is_some() {
                    return None;
                }
                key = Some(code(other)?);
            }
        }
    }
    let key = key?;
    // A letter alone would be taken away from every program, so only function keys may stand alone.
    let function = (u32::from(VK_F1)..=u32::from(VK_F24)).contains(&key);
    (held != 0 || function).then_some((held | MOD_NOREPEAT, key))
}

fn code(name: &str) -> Option<u32> {
    if let [c] = name.as_bytes()
        && c.is_ascii_alphanumeric()
    {
        return Some(u32::from(c.to_ascii_uppercase()));
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then(|| u32::from(VK_F1) + n - 1);
    }
    let k = match name {
        "insert" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "delete" => VK_DELETE,
        "pause" => VK_PAUSE,
        "scrolllock" => VK_SCROLL,
        "space" => VK_SPACE,
        "tab" => VK_TAB,
        _ => return None,
    };
    Some(u32::from(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts() {
        assert_eq!(parse("Ctrl+Shift+O"), Some((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'O'))));
        assert_eq!(parse("alt + F10"), Some((MOD_ALT | MOD_NOREPEAT, u32::from(VK_F10))));
        assert_eq!(parse("F12"), Some((MOD_NOREPEAT, u32::from(VK_F12))));
        for bad in ["", "O", "Ctrl", "Ctrl+", "Ctrl+A+B", "F25", "Ctrl+Nope"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
