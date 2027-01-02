// SPDX-License-Identifier: MIT
//
// /etc/hotkeys.toml: `user = "name"` and a [keys] table of
// "Combination" = "command" lines. A small reader of just that shape, so
// the package needs no TOML library.

pub const SHIFT: u8 = 1;
pub const CTRL: u8 = 2;
pub const ALT: u8 = 4;
pub const SUPER: u8 = 8;

/// Key names and their scancodes (orbclient's, which inputd uses).
const KEYS: &[(&str, u8)] = &[
    ("a", 0x1e), ("b", 0x30), ("c", 0x2e), ("d", 0x20), ("e", 0x12), ("f", 0x21),
    ("g", 0x22), ("h", 0x23), ("i", 0x17), ("j", 0x24), ("k", 0x25), ("l", 0x26),
    ("m", 0x32), ("n", 0x31), ("o", 0x18), ("p", 0x19), ("q", 0x10), ("r", 0x13),
    ("s", 0x1f), ("t", 0x14), ("u", 0x16), ("v", 0x2f), ("w", 0x11), ("x", 0x2d),
    ("y", 0x15), ("z", 0x2c),
    ("0", 0x0b), ("1", 0x02), ("2", 0x03), ("3", 0x04), ("4", 0x05), ("5", 0x06),
    ("6", 0x07), ("7", 0x08), ("8", 0x09), ("9", 0x0a),
    ("f1", 0x3b), ("f2", 0x3c), ("f3", 0x3d), ("f4", 0x3e), ("f5", 0x3f), ("f6", 0x40),
    ("f7", 0x41), ("f8", 0x42), ("f9", 0x43), ("f10", 0x44), ("f11", 0x57), ("f12", 0x58),
    ("up", 0x48), ("down", 0x50), ("left", 0x4b), ("right", 0x4d),
    ("pageup", 0x49), ("pagedown", 0x51), ("home", 0x47), ("end", 0x4f),
    ("insert", 0x52), ("delete", 0x53), ("enter", 0x1c), ("space", 0x39), ("tab", 0x0f),
    ("esc", 0x01), ("backspace", 0x0e), ("minus", 0x0c), ("equals", 0x0d),
    ("comma", 0x33), ("period", 0x34), ("slash", 0x35), ("semicolon", 0x27),
    ("quote", 0x28), ("tick", 0x29), ("bracketleft", 0x1a), ("bracketright", 0x1b),
    ("backslash", 0x2b), ("num0", 0x70), ("num1", 0x71), ("num2", 0x72), ("num3", 0x73),
    ("num4", 0x74), ("num5", 0x75), ("num6", 0x76), ("num7", 0x77), ("num8", 0x78),
    ("num9", 0x79), ("printscreen", 0x37), ("print", 0x37),
    ("volumemute", 0xa0), ("volumedown", 0xae),
    ("volumeup", 0xb0),
];

/// Super combinations the system uses: inputd's terminal switching and
/// Orbital's shortcuts. (modifiers, scancode); Super+F1..F12 are checked
/// apart.
const TAKEN: &[(u8, u8)] = &[
    (SUPER, 0x10), (SUPER, 0x14), (SUPER, 0x0f), (SUPER, 0x70), (SUPER, 0x32), (SUPER, 0x1c),
    (SUPER, 0x48), (SUPER, 0x50), (SUPER, 0x4b), (SUPER, 0x4d),
    (SUPER | SHIFT, 0x48), (SUPER | SHIFT, 0x50), (SUPER | SHIFT, 0x4b), (SUPER | SHIFT, 0x4d),
    (SUPER, 0x2e), (SUPER, 0x2d), (SUPER, 0x2f), (SUPER, 0x1a), (SUPER, 0x1b), (SUPER, 0x2b),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub name: String,
    pub mods: u8,
    pub code: u8,
    pub command: Vec<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub user: Option<String>,
    pub bindings: Vec<Binding>,
    /// Lines that were left out, with the reason.
    pub problems: Vec<String>,
}

/// "Super+Shift+1" to (modifiers, scancode).
pub fn parse_combo(s: &str) -> Result<(u8, u8), String> {
    let mut mods = 0u8;
    let mut code = None;
    for part in s.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        let bit = match part.as_str() {
            "super" | "win" | "meta" | "logo" => SUPER,
            "ctrl" | "control" => CTRL,
            "alt" => ALT,
            "shift" => SHIFT,
            _ => 0,
        };
        if bit != 0 {
            mods |= bit;
            continue;
        }
        if code.is_some() {
            return Err(format!("{s}: more than one key"));
        }
        code = Some(
            KEYS.iter()
                .find(|(name, _)| *name == part)
                .map(|&(_, c)| c)
                .ok_or_else(|| format!("{s}: unknown key {part}"))?,
        );
    }
    let code = code.ok_or_else(|| format!("{s}: no key, only modifiers"))?;
    // inputd refuses these too: a hot key must not be something people type.
    if mods & (SUPER | CTRL | ALT) == 0 {
        return Err(format!("{s}: needs Super, Ctrl or Alt"));
    }
    if mods & SUPER != 0 && matches!(code, 0x3b..=0x44 | 0x57 | 0x58) {
        return Err(format!("{s}: Super+F1..F12 switch terminals"));
    }
    if TAKEN.contains(&(mods, code)) {
        return Err(format!("{s}: an Orbital shortcut"));
    }
    Ok((mods, code))
}

/// A double-quoted string at the start of `s`: (its text, the rest).
fn quoted(s: &str) -> Option<(String, &str)> {
    let s = s.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &s[i + 1..])),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// Splits a command at spaces; double quotes keep spaces in one argument.
pub fn split_command(s: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut any = false;
    for c in s.chars() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                any = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if any {
                    args.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        args.push(cur);
    }
    args
}

pub fn parse(text: &str) -> Config {
    let mut config = Config::default();
    let mut section = String::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let n = n + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_string();
            continue;
        }
        // key = "value", the key bare or quoted.
        let (key, rest) = match quoted(line) {
            Some((k, rest)) => (k, rest),
            None => match line.split_once('=') {
                Some((k, _)) => (k.trim().to_string(), &line[k.len()..]),
                None => {
                    config.problems.push(format!("line {n}: not key = \"value\""));
                    continue;
                }
            },
        };
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            config.problems.push(format!("line {n}: no ="));
            continue;
        };
        let Some((value, tail)) = quoted(rest.trim_start()) else {
            config.problems.push(format!("line {n}: the value must be in double quotes"));
            continue;
        };
        let tail = tail.trim();
        if !(tail.is_empty() || tail.starts_with('#')) {
            config.problems.push(format!("line {n}: text after the value"));
            continue;
        }
        match section.as_str() {
            "" if key == "user" => config.user = Some(value),
            "keys" => match parse_combo(&key) {
                Ok((mods, code)) => {
                    let command = split_command(&value);
                    if command.is_empty() {
                        config.problems.push(format!("line {n}: {key}: no command"));
                    } else if config.bindings.iter().any(|b| b.mods == mods && b.code == code) {
                        config.problems.push(format!("line {n}: {key} is bound twice"));
                    } else {
                        config.bindings.push(Binding { name: key, mods, code, command });
                    }
                }
                Err(err) => config.problems.push(format!("line {n}: {err}")),
            },
            _ => config.problems.push(format!("line {n}: unknown setting {key}")),
        }
    }
    config
}

/// The list inputd's hotkeys handle takes: "<modifiers> <scancode>" lines.
pub fn handle_list(bindings: &[Binding]) -> String {
    bindings.iter().map(|b| format!("{} {}\n", b.mods, b.code)).collect()
}

/// A line the handle reports, back to the binding.
pub fn find<'a>(bindings: &'a [Binding], line: &str) -> Option<&'a Binding> {
    let mut parts = line.split_whitespace();
    let mods: u8 = parts.next()?.parse().ok()?;
    let code: u8 = parts.next()?.parse().ok()?;
    bindings.iter().find(|b| b.mods == mods && b.code == code)
}

/// uid, gid and home directory of `user` in /etc/passwd (Redox: fields
/// separated by ';', also ':' as elsewhere).
pub fn lookup_user(passwd: &str, user: &str) -> Option<(u32, u32, String)> {
    passwd.lines().find_map(|line| {
        let sep = if line.contains(';') { ';' } else { ':' };
        let f: Vec<&str> = line.split(sep).collect();
        if f.first() != Some(&user) {
            return None;
        }
        // Redox: name;uid;gid;full name;home;shell. Unix: name:x:uid:gid:gecos:home:shell.
        let (uid, gid, home) = if sep == ';' { (f.get(1)?, f.get(2)?, f.get(4)) } else { (f.get(2)?, f.get(3)?, f.get(5)) };
        Some((uid.parse().ok()?, gid.parse().ok()?, home.map_or(String::from("/"), |h| h.to_string())))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos() {
        assert_eq!(parse_combo("Super+1"), Ok((SUPER, 0x02)));
        assert_eq!(parse_combo("super + shift + pageup"), Ok((SUPER | SHIFT, 0x49)));
        assert_eq!(parse_combo("Ctrl+Alt+Delete"), Ok((CTRL | ALT, 0x53)));
        assert!(parse_combo("Super+F3").is_err(), "VT switching");
        assert!(parse_combo("Super+Q").is_err(), "Orbital");
        assert!(parse_combo("Super+T").is_err(), "Orbital: a terminal");
        assert!(parse_combo("Super+Up").is_err(), "Orbital");
        assert_eq!(parse_combo("Super+Ctrl+Up"), Ok((SUPER | CTRL, 0x48)));
        assert!(parse_combo("Super").is_err());
        assert!(parse_combo("Super+1+2").is_err());
        assert!(parse_combo("Super+Foo").is_err());
        assert!(parse_combo("F5").is_err(), "no modifier");
        assert!(parse_combo("Shift+A").is_err(), "Shift alone");
        assert_eq!(parse_combo("Ctrl+F5"), Ok((CTRL, 0x3f)));
        assert_eq!(parse_combo("Alt+Shift+A"), Ok((ALT | SHIFT, 0x1e)));
    }

    #[test]
    fn config_file() {
        let text = "# x\nuser = \"user\"\n\n[keys]\n\"Super+1\" = \"ddc set input 15\"\n\"Super+2\" = \"ddc set input 17\" # HDMI\nSuper+3 = \"sh -c \\\"echo hi\\\"\"\n\"Super+Q\" = \"x\"\n\"Super+1\" = \"again\"\n\"Super+4\" = bare\nfoo = \"bar\"\n";
        let c = parse(text);
        assert_eq!(c.user.as_deref(), Some("user"));
        assert_eq!(c.bindings.len(), 3);
        assert_eq!(c.bindings[0].command, vec!["ddc", "set", "input", "15"]);
        assert_eq!((c.bindings[1].mods, c.bindings[1].code), (SUPER, 0x03));
        assert_eq!(c.bindings[2].command, vec!["sh", "-c", "echo hi"]);
        assert_eq!(c.problems.len(), 4, "{:?}", c.problems);
        assert_eq!(handle_list(&c.bindings), "8 2\n8 3\n8 4\n");
        assert_eq!(find(&c.bindings, "8 3\n").map(|b| b.name.as_str()), Some("Super+2"));
        assert!(find(&c.bindings, "0 3").is_none());
    }

    #[test]
    fn shipped_config_is_clean() {
        let c = parse(include_str!("../res/hotkeys.toml"));
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        assert_eq!(c.user.as_deref(), Some("user"));
        assert_eq!(c.bindings.len(), 7);
        // The screenshot (#20): Print, and S for keyboards with Print on Fn.
        for (name, mods, code) in [("Super+Print", SUPER, 0x37), ("Super+S", SUPER, 0x1f)] {
            let b = c.bindings.iter().find(|b| b.name == name).expect(name);
            assert_eq!((b.mods, b.code), (mods, code));
            assert_eq!(b.command, ["screenshot"]);
        }
    }

    #[test]
    fn users() {
        let passwd = "root;0;0;root;/root;/usr/bin/ion\nuser;1000;1000;user;/home/user;/usr/bin/ion\n";
        assert_eq!(lookup_user(passwd, "user"), Some((1000, 1000, "/home/user".into())));
        assert_eq!(lookup_user(passwd, "nobody"), None);
        assert_eq!(lookup_user("pi:x:1001:1002::/home/pi:/bin/sh\n", "pi"), Some((1001, 1002, "/home/pi".into())));
    }
}
