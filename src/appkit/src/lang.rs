//! German or English, as the desktop does it (redox-rpi desktop-autostart):
//! LC_ALL, LC_MESSAGES, then LANG; without any of them German when the
//! keyboard layout in /etc/keymap is `de`, else English.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    De,
    En,
}

impl Lang {
    pub fn detect() -> Lang {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(v) = std::env::var(var) {
                if !v.is_empty() {
                    return Lang::from_name(&v);
                }
            }
        }
        match std::fs::read_to_string("/etc/keymap") {
            Ok(k) if keymap_name(&k) == Some("de") => Lang::De,
            _ => Lang::En,
        }
    }

    /// `de`, `de_DE.UTF-8`, `de_AT` ... are German, everything else English.
    pub fn from_name(name: &str) -> Lang {
        if name.to_ascii_lowercase().starts_with("de") {
            Lang::De
        } else {
            Lang::En
        }
    }

    /// Picks the text of this language.
    pub fn t<'a>(self, de: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::De => de,
            Lang::En => en,
        }
    }

    pub fn month_name(self, month: u32) -> &'static str {
        const DE: [&str; 12] = [
            "Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober",
            "November", "Dezember",
        ];
        const EN: [&str; 12] = [
            "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
            "November", "December",
        ];
        let i = (month.clamp(1, 12) - 1) as usize;
        match self {
            Lang::De => DE[i],
            Lang::En => EN[i],
        }
    }

    /// Weekday names, Monday = 0.
    pub fn weekday(self, day: u32) -> &'static str {
        const DE: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];
        const EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
        let i = (day % 7) as usize;
        match self {
            Lang::De => DE[i],
            Lang::En => EN[i],
        }
    }

    /// Short weekday names, Monday = 0.
    pub fn weekday_short(self, day: u32) -> &'static str {
        const DE: [&str; 7] = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];
        const EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        let i = (day % 7) as usize;
        match self {
            Lang::De => DE[i],
            Lang::En => EN[i],
        }
    }

    /// A date as people of this language write it: 24.12.2026 or 2026-12-24.
    pub fn date(self, d: crate::date::Date) -> String {
        match self {
            Lang::De => format!("{}.{}.{}", d.day, d.month, d.year),
            Lang::En => d.iso(),
        }
    }
}

/// The layout in /etc/keymap: its first line that is not empty and no
/// comment (the file starts with "# Keyboard layout, read at boot ...").
fn keymap_name(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keymap() {
        assert_eq!(keymap_name("# Keyboard layout, read at boot\nde\n"), Some("de"));
        assert_eq!(keymap_name("us"), Some("us"));
        assert_eq!(keymap_name("# only a comment\n"), None);
    }
    #[test]
    fn names() {
        assert_eq!(Lang::from_name("de_DE.UTF-8"), Lang::De);
        assert_eq!(Lang::from_name("C"), Lang::En);
        assert_eq!(Lang::from_name("en_US"), Lang::En);
    }
}
