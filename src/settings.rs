use std::path::PathBuf;
use std::sync::Mutex;
pub use crate::i18n::Language;
pub use crate::models::ToolKeybindings;

#[derive(Clone, Debug, PartialEq)]
pub struct AppSettings {
    pub language: Language,
    pub global_hotkey: String, // "Ctrl+2", "F8", "Ctrl+Alt+D", "Win+Alt+D"
    pub autostart: bool,
    pub check_updates: bool,
    pub last_color: (u8, u8, u8),
    pub last_thickness: f32,
    pub double_click_ms: u32,
    pub keybindings: ToolKeybindings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            global_hotkey: "Ctrl+2".to_string(),
            autostart: false,
            check_updates: true,
            last_color: (255, 59, 48),
            last_thickness: 4.0,
            double_click_ms: 350,
            keybindings: ToolKeybindings::default(),
        }
    }
}

static CURRENT_SETTINGS: Mutex<Option<AppSettings>> = Mutex::new(None);

pub fn get_settings() -> AppSettings {
    if let Ok(guard) = CURRENT_SETTINGS.lock() {
        if let Some(s) = guard.as_ref() {
            return s.clone();
        }
    }
    let loaded = load_settings();
    if let Ok(mut guard) = CURRENT_SETTINGS.lock() {
        *guard = Some(loaded.clone());
    }
    loaded
}

#[allow(dead_code)]
pub fn update_settings<F: FnOnce(&mut AppSettings)>(f: F) {
    let mut current = get_settings();
    f(&mut current);
    save_settings(&current);
    if let Ok(mut guard) = CURRENT_SETTINGS.lock() {
        *guard = Some(current);
    }
}

fn get_portable_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return Some(dir.join("DrawIt.json"));
        }
    }
    None
}

fn get_appdata_path() -> Option<PathBuf> {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("DrawIt");
        let _ = std::fs::create_dir_all(&dir);
        return Some(dir.join("settings.json"));
    }
    None
}

fn parse_bool(text: &str, key: &str, default: bool) -> bool {
    let p = format!("\"{}\":", key);
    if let Some(idx) = text.find(&p) {
        let rest = text[idx + p.len()..].trim_start();
        if rest.starts_with("true") {
            return true;
        } else if rest.starts_with("false") {
            return false;
        }
    }
    default
}

fn parse_string(text: &str, key: &str, default: &str) -> String {
    let p = format!("\"{}\":", key);
    if let Some(idx) = text.find(&p) {
        let rest = text[idx + p.len()..].trim_start();
        if let Some(start_q) = rest.find('"') {
            let after_q = &rest[start_q + 1..];
            if let Some(end_q) = after_q.find('"') {
                return after_q[..end_q].to_string();
            }
        }
    }
    default.to_string()
}

fn parse_char(text: &str, key: &str, default: char) -> char {
    let s = parse_string(text, key, "");
    s.chars().next().map(|c| c.to_ascii_uppercase()).unwrap_or(default)
}

fn parse_f32(text: &str, key: &str, default: f32) -> f32 {
    let p = format!("\"{}\":", key);
    if let Some(idx) = text.find(&p) {
        let rest = text[idx + p.len()..].trim_start();
        let end_idx = rest.find(|c: char| !c.is_digit(10) && c != '.' && c != '-').unwrap_or(rest.len());
        if let Ok(v) = rest[..end_idx].trim().parse::<f32>() {
            return v;
        }
    }
    default
}

fn parse_color(text: &str, default: (u8, u8, u8)) -> (u8, u8, u8) {
    let p = "\"last_color\":";
    if let Some(idx) = text.find(p) {
        let rest = text[idx + p.len()..].trim_start();
        if let Some(open) = rest.find('[') {
            if let Some(close) = rest[open..].find(']') {
                let inside = &rest[open + 1..open + close];
                let parts: Vec<u8> = inside.split(',').filter_map(|s| s.trim().parse::<u8>().ok()).collect();
                if parts.len() == 3 {
                    return (parts[0], parts[1], parts[2]);
                }
            }
        }
    }
    default
}

pub fn load_settings() -> AppSettings {
    let mut defaults = AppSettings::default();

    // Check autostart directly from system registry as well
    defaults.autostart = crate::tray::is_autostart_enabled();

    let paths = [get_portable_path(), get_appdata_path()];
    for p_opt in paths {
        if let Some(p) = p_opt {
            if p.exists() {
                if let Ok(text) = std::fs::read_to_string(&p) {
                    let lang_str = parse_string(&text, "language", defaults.language.as_str());
                    defaults.language = Language::from_str(&lang_str);
                    defaults.global_hotkey = parse_string(&text, "global_hotkey", &defaults.global_hotkey);
                    defaults.autostart = parse_bool(&text, "autostart", defaults.autostart);
                    defaults.check_updates = parse_bool(&text, "check_updates", defaults.check_updates);
                    defaults.last_color = parse_color(&text, defaults.last_color);
                    defaults.last_thickness = parse_f32(&text, "last_thickness", defaults.last_thickness);
                    defaults.double_click_ms = (parse_f32(&text, "double_click_ms", defaults.double_click_ms as f32).round() as u32).clamp(150, 700);

                    let mut kb = ToolKeybindings::default();
                    kb.freehand = parse_char(&text, "freehand", kb.freehand);
                    kb.line = parse_char(&text, "line", kb.line);
                    kb.arrow = parse_char(&text, "arrow", kb.arrow);
                    kb.rectangle = parse_char(&text, "rectangle", kb.rectangle);
                    kb.filled_rectangle = parse_char(&text, "filled_rectangle", kb.filled_rectangle);
                    kb.circle = parse_char(&text, "circle", kb.circle);
                    kb.badge = parse_char(&text, "badge", kb.badge);
                    kb.curve = parse_char(&text, "curve", kb.curve);
                    kb.text = parse_char(&text, "text", kb.text);
                    kb.blur = parse_char(&text, "blur", kb.blur);
                    kb.snip = parse_char(&text, "snip", kb.snip);
                    kb.pipette = parse_char(&text, "pipette", kb.pipette);
                    defaults.keybindings = kb;

                    return defaults;
                }
            }
        }
    }

    defaults
}

pub fn save_settings(s: &AppSettings) {
    if let Ok(mut guard) = CURRENT_SETTINGS.lock() {
        *guard = Some(s.clone());
    }

    let kb = &s.keybindings;
    let json = format!(
        "{{\n  \"language\": \"{}\",\n  \"global_hotkey\": \"{}\",\n  \"autostart\": {},\n  \"check_updates\": {},\n  \"last_color\": [{}, {}, {}],\n  \"last_thickness\": {:.1},\n  \"double_click_ms\": {},\n  \"keybindings\": {{\n    \"freehand\": \"{}\",\n    \"line\": \"{}\",\n    \"arrow\": \"{}\",\n    \"rectangle\": \"{}\",\n    \"filled_rectangle\": \"{}\",\n    \"circle\": \"{}\",\n    \"badge\": \"{}\",\n    \"curve\": \"{}\",\n    \"text\": \"{}\",\n    \"blur\": \"{}\",\n    \"snip\": \"{}\",\n    \"pipette\": \"{}\"\n  }}\n}}\n",
        s.language.as_str(),
        s.global_hotkey,
        s.autostart,
        s.check_updates,
        s.last_color.0, s.last_color.1, s.last_color.2,
        s.last_thickness,
        s.double_click_ms.clamp(150, 700),
        kb.freehand,
        kb.line,
        kb.arrow,
        kb.rectangle,
        kb.filled_rectangle,
        kb.circle,
        kb.badge,
        kb.curve,
        kb.text,
        kb.blur,
        kb.snip,
        kb.pipette,
    );

    // Sync autostart with Windows Registry
    let curr_reg = crate::tray::is_autostart_enabled();
    if curr_reg != s.autostart {
        crate::tray::set_autostart_enabled(s.autostart);
    }

    // Try portable path first, fallback to AppData
    if let Some(p) = get_portable_path() {
        if std::fs::write(&p, &json).is_ok() {
            return;
        }
    }

    if let Some(p) = get_appdata_path() {
        let _ = std::fs::write(&p, &json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_json_parsing() {
        let json = r#"{
  "language": "en",
  "global_hotkey": "F8",
  "autostart": true,
  "check_updates": false,
  "last_color": [10, 200, 50],
  "last_thickness": 8.5,
  "double_click_ms": 480,
  "keybindings": {
    "freehand": "B",
    "line": "K",
    "arrow": "A"
  }
}"#;

        assert_eq!(Language::from_str(&parse_string(json, "language", "hu")), Language::En);
        assert_eq!(parse_string(json, "global_hotkey", "Ctrl+2"), "F8");
        assert_eq!(parse_bool(json, "autostart", false), true);
        assert_eq!(parse_bool(json, "check_updates", true), false);
        assert_eq!(parse_color(json, (0, 0, 0)), (10, 200, 50));
        assert_eq!(parse_f32(json, "last_thickness", 4.0), 8.5);
        assert_eq!(parse_f32(json, "double_click_ms", 350.0) as u32, 480);
        assert_eq!(parse_char(json, "freehand", 'P'), 'B');
        assert_eq!(parse_char(json, "line", 'L'), 'K');
        assert_eq!(parse_char(json, "arrow", 'A'), 'A');
        assert_eq!(parse_char(json, "circle", 'C'), 'C');
    }
}
