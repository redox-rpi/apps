//! A small part of TOML, enough for the apps' data files: top-level keys,
//! `[[table]]` arrays and `[table]`s, values as strings or bare numbers.
//! People can read and edit the files with any text editor.

use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    /// The name in `[[name]]`; empty for the keys at the top.
    pub section: String,
    pub fields: Vec<(String, String)>,
}

impl Record {
    pub fn new(section: &str) -> Self {
        Record { section: section.to_string(), fields: Vec::new() }
    }
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    pub fn set(&mut self, key: &str, value: &str) -> &mut Self {
        self.fields.push((key.to_string(), value.to_string()));
        self
    }
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if let Some(inner) = v.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(o) => out.push(o),
                    None => {}
                },
                c => out.push(c),
            }
        }
        out
    } else if let Some(inner) = v.strip_prefix('\'') {
        inner.split('\'').next().unwrap_or("").to_string()
    } else {
        // A bare value: cut a comment off.
        v.split('#').next().unwrap_or("").trim().to_string()
    }
}

fn quote(v: &str) -> String {
    let mut s = String::from("\"");
    for c in v.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\t' => s.push_str("\\t"),
            c if c.is_control() => {}
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// Reads the records; the first one holds the top-level keys.
pub fn parse(text: &str) -> Vec<Record> {
    let mut out = vec![Record::new("")];
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix("[[").and_then(|l| l.split("]]").next()) {
            out.push(Record::new(name.trim()));
        } else if let Some(name) = line.strip_prefix('[').and_then(|l| l.split(']').next()) {
            out.push(Record::new(name.trim()));
        } else if let Some((k, v)) = line.split_once('=') {
            let k = k.trim().trim_matches('"').to_string();
            out.last_mut().unwrap().fields.push((k, unquote(v)));
        }
    }
    out
}

/// Writes the records. Numbers stay bare when `bare` names their key.
pub fn write(header: &str, records: &[Record], bare: &[&str]) -> String {
    let mut s = String::new();
    for l in header.lines() {
        s.push_str("# ");
        s.push_str(l);
        s.push('\n');
    }
    for r in records {
        s.push('\n');
        if !r.section.is_empty() {
            s.push_str(&format!("[[{}]]\n", r.section));
        }
        for (k, v) in &r.fields {
            let val = if bare.contains(&k.as_str()) && v.parse::<i64>().is_ok() { v.clone() } else { quote(v) };
            s.push_str(&format!("{k} = {val}\n"));
        }
    }
    s
}

/// `$HOME/.config/<app>/<file>`.
pub fn data_path(app: &str, file: &str) -> PathBuf {
    let home = std::env::var("HOME").ok().filter(|h| !h.is_empty()).unwrap_or_else(|| "/home/user".into());
    PathBuf::from(home).join(".config").join(app).join(file)
}

/// Reads the file; an empty list when there is none yet.
pub fn load(path: &PathBuf) -> Result<Vec<Record>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(parse(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![Record::new("")]),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Writes the file through a temporary one, so a crash leaves the old one.
pub fn save(path: &PathBuf, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    if std::fs::rename(&tmp, path).is_err() {
        // A file system without rename: write in place.
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut a = Record::new("event");
        a.set("date", "2026-12-24").set("title", "Say \"hi\" \\ ok");
        let mut top = Record::new("");
        top.set("version", "1");
        let text = write("test file", &[top.clone(), a.clone()], &["version"]);
        assert!(text.contains("version = 1\n"));
        let back = parse(&text);
        assert_eq!(back, vec![top, a]);
    }
    #[test]
    fn hand_written() {
        let r = parse("# x\nname = 'Max' # c\n[[event]]\ndate=\"2026-01-02\"\nn = 5 # five\n");
        assert_eq!(r[0].get("name"), Some("Max"));
        assert_eq!(r[1].get("n"), Some("5"));
    }
}
