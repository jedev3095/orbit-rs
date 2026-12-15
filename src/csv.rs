use crate::creds::{SavedLogin, roblox_website};
use crate::limits::*;

pub struct ImportRow {
    pub number: usize,
    pub login: Option<SavedLogin>,
    pub name: String,
    pub username: String,
    pub website: String,
    pub reason: String,
    pub selected: bool,
    pub can_select: bool,
}

pub struct ImportPlan {
    pub rows: Vec<ImportRow>,
}

fn norm(v: &str) -> String {
    v.trim()
        .trim_start_matches('\u{feff}')
        .to_lowercase()
        .replace(['_', ' '], "")
}

fn parse(csv: &str) -> Result<Vec<Vec<String>>, String> {
    let mut records: Vec<Vec<String>> = vec![];
    let mut fields: Vec<String> = vec![];
    let mut value = String::new();
    let (mut quoted, mut closed) = (false, false);
    let chars: Vec<char> = csv.trim_start_matches('\u{feff}').chars().collect();
    let mut i = 0;
    let end_field =
        |fields: &mut Vec<String>, value: &mut String, closed: &mut bool| -> Result<(), String> {
            fields.push(std::mem::take(value));
            *closed = false;
            if fields.len() > MAX_CSV_COLS {
                Err("The CSV has too many columns.".into())
            } else {
                Ok(())
            }
        };
    while i < chars.len() {
        let c = chars[i];
        if quoted {
            if c != '"' {
                value.push(c);
            } else if chars.get(i + 1) == Some(&'"') {
                value.push('"');
                i += 1;
            } else {
                quoted = false;
                closed = true;
            }
            i += 1;
            continue;
        }
        if c == ',' {
            end_field(&mut fields, &mut value, &mut closed)?;
            i += 1;
            continue;
        }
        if c == '\r' || c == '\n' {
            end_field(&mut fields, &mut value, &mut closed)?;
            let blank = fields.len() == 1 && fields[0].is_empty();
            let done = std::mem::take(&mut fields);
            if !blank {
                records.push(done);
            }
            if records.len() > MAX_CSV_ROWS + 1 {
                return Err("CSV imports are limited to 5,000 rows.".into());
            }
            if c == '\r' && chars.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            i += 1;
            continue;
        }
        if closed {
            return Err(
                "Unexpected characters after a quoted CSV field. No logins were imported.".into(),
            );
        }
        if c == '"' {
            if !value.is_empty() {
                return Err("Malformed CSV quoting. No logins were imported.".into());
            }
            quoted = true;
        } else {
            value.push(c);
        }
        i += 1;
    }
    if quoted {
        return Err("The CSV contains an unclosed quoted field. No logins were imported.".into());
    }
    if !fields.is_empty() || !value.is_empty() || closed {
        end_field(&mut fields, &mut value, &mut closed)?;
        let blank = fields.len() == 1 && fields[0].is_empty();
        if !blank {
            records.push(fields);
        }
    }
    Ok(records)
}

fn robloxish(site: &str) -> bool {
    if roblox_website(site) {
        return true;
    }
    url::Url::parse(site).is_ok_and(|u| {
        u.scheme() == "androidapp"
            && u.host_str()
                .is_some_and(|h| h.eq_ignore_ascii_case("com.roblox.client"))
    })
}

fn show_sites(sites: &[&str]) -> String {
    let mut labels: Vec<String> = vec![];
    for s in sites {
        let text = if s.contains("://") {
            s.to_string()
        } else {
            format!("https://{s}")
        };
        let label = match url::Url::parse(&text) {
            Ok(u) if u.host_str().is_some_and(|h| !h.is_empty()) => {
                if u.scheme() == "androidapp" {
                    format!("androidapp://{}", u.host_str().unwrap_or(""))
                } else {
                    u.host_str().unwrap_or("").to_string()
                }
            }
            _ => "[unrecognized website format]".to_string(),
        };
        if !labels.iter().any(|l| l.eq_ignore_ascii_case(&label)) {
            labels.push(label);
        }
    }
    if labels.is_empty() {
        "[none]".into()
    } else {
        labels.join(", ")
    }
}

pub fn read(csv: &str) -> Result<ImportPlan, String> {
    if csv.len() > MAX_CSV_BYTES {
        return Err("CSV imports are limited to 8 MB.".into());
    }
    let records = parse(csv)?;
    let Some(headers) = records.first() else {
        return Err("The CSV has no header.".into());
    };
    let names: Vec<String> = headers.iter().map(|h| norm(h)).collect();
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    if sorted.len() != names.len() {
        return Err("Duplicate CSV headers are ambiguous. No logins were imported.".into());
    }
    let find = |canonical: &str, aliases: &[&str]| -> Result<Option<usize>, String> {
        if let Some(i) = names.iter().position(|n| n == canonical) {
            return Ok(Some(i));
        }
        let hits: Vec<usize> = names
            .iter()
            .enumerate()
            .filter(|(_, n)| aliases.contains(&n.as_str()))
            .map(|(i, _)| i)
            .collect();
        if hits.len() > 1 {
            return Err("Multiple columns match one login field. Use an unmodified password-manager export.".into());
        }
        Ok(hits.first().copied())
    };
    let user = find("loginusername", &["username", "user", "login"])?;
    let pass = find("loginpassword", &["password"])?;
    let site = find("loginuri", &["url", "website", "loginurl"])?;
    let title = find("name", &["title"])?;
    let kind = find("type", &[])?;
    let (Some(user), Some(pass), Some(site)) = (user, pass, site) else {
        return Err("Expected website/url, username and password columns (or Bitwarden login_uri, login_username and login_password).".into());
    };
    let mut rows = vec![];
    for (index, fields) in records.iter().enumerate().skip(1) {
        let number = index + 1;
        if fields.len() != headers.len() {
            return Err(format!(
                "CSV record {number} has an unexpected number of fields. No logins were imported."
            ));
        }
        let get = |i: Option<usize>| i.map(|i| fields[i].clone()).unwrap_or_default();
        let mut label = get(title);
        if label.is_empty() {
            label = "Roblox".into();
        }
        let label: String = label.chars().take(MAX_NAME_LEN).collect();
        let username = fields[user].trim().to_string();
        let secret = fields[pass].clone();
        let sites_raw = fields[site].trim().to_string();
        let sites: Vec<&str> = sites_raw
            .split([',', '\r', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let roblox = sites.iter().any(|s| robloxish(s));
        let (mut reason, mut can_select, mut selected) = ("Roblox login".to_string(), true, true);
        if kind.is_some() && !get(kind).trim().eq_ignore_ascii_case("login") {
            (reason, can_select, selected) = ("Not a login item".into(), false, false);
        } else if username.is_empty() {
            (reason, can_select, selected) = ("Missing username/email".into(), false, false);
        } else if secret.is_empty() {
            (reason, can_select, selected) =
                ("No password (possibly passkey-only)".into(), false, false);
        } else if username.chars().count() > MAX_USER_LEN || secret.chars().count() > MAX_PASS_LEN {
            (reason, can_select, selected) =
                ("Username/password exceeds limits".into(), false, false);
        } else if sites_raw.is_empty() {
            (reason, selected) = (
                "No website: tick only if this is a Roblox login".into(),
                false,
            );
        } else if !roblox {
            (reason, selected) = (
                "Website not recognized: tick only if this is a Roblox login".into(),
                false,
            );
        }
        let login = can_select.then(|| SavedLogin {
            name: label.clone(),
            username: username.clone(),
            password: secret.clone(),
            ..SavedLogin::default()
        });
        let shown = if username.chars().count() <= MAX_USER_LEN {
            username
        } else {
            "[too long]".into()
        };
        rows.push(ImportRow {
            number,
            login,
            name: label,
            username: shown,
            website: show_sites(&sites),
            reason,
            selected,
            can_select,
        });
    }
    Ok(ImportPlan { rows })
}
