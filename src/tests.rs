use crate::control::authorized;
use crate::creds::{self, CredentialVault, SavedLogin};
use crate::launch::LaunchTarget;
use crate::models::*;
use crate::vault::{self, Vault};
use crate::{csv, legacy};

const PASS: &str = "correct horse battery";

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "orbit-rs-test-{name}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn login(user: &str, pass: &str) -> SavedLogin {
    SavedLogin {
        name: user.into(),
        username: user.into(),
        password: pass.into(),
        ..SavedLogin::default()
    }
}

#[test]
fn backup_round_trips_and_rejects_wrong_password() {
    let mut db = Database::default();
    db.accounts.push(Account {
        user_id: 7,
        username: "u".into(),
        security_token: "x".repeat(30),
        ..Account::default()
    });
    let bytes = vault::encode_backup(&db, PASS).unwrap();
    assert_eq!(
        vault::decode_backup(&bytes, PASS).unwrap().accounts[0].user_id,
        7
    );
    assert!(vault::decode_backup(&bytes, "wrong password!!").is_err());
    let mut flipped = bytes.clone();
    *flipped.last_mut().unwrap() ^= 1;
    assert!(vault::decode_backup(&flipped, PASS).is_err());
    assert!(vault::encode_backup(&db, "short").is_err());
}

#[test]
fn vault_saves_and_reloads_with_dpapi() {
    let dir = scratch("vault");
    let mut v = Vault::new(&dir);
    v.data.accounts.push(Account {
        user_id: 9,
        username: "a".into(),
        security_token: "y".repeat(30),
        ..Account::default()
    });
    v.save().unwrap();
    v.data.accounts[0].alias = "b".into();
    v.save().unwrap();
    let previous = std::fs::read(dir.join("vault.dat.backup")).unwrap();
    // An unchanged save, as on shutdown, keeps the older copy.
    v.save().unwrap();
    assert_eq!(std::fs::read(dir.join("vault.dat.backup")).unwrap(), previous);
    let mut again = Vault::new(&dir);
    again.load().unwrap();
    assert_eq!(again.data.accounts.len(), 1);
    std::fs::write(dir.join("vault.dat"), b"garbage").unwrap();
    assert!(Vault::new(&dir).load().is_err());
    assert!(std::fs::read(dir.join("vault.dat")).unwrap() == b"garbage");
}

#[test]
#[ignore = "Reads local C# vault copies; run explicitly for compatibility checks."]
fn reads_the_existing_csharp_vault_when_present() {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let source = std::path::Path::new(&base).join("Orbit").join("vault.dat");
    if !source.exists() {
        return;
    }
    let dir = scratch("compat");
    std::fs::copy(&source, dir.join("vault.dat")).unwrap();
    let mut v = Vault::new(&dir);
    v.load().expect("C# vault should open");
    println!(
        "compat: {} accounts, {} games",
        v.data.accounts.len(),
        v.data.games.len()
    );
    let logins = std::path::Path::new(&base).join("Orbit").join("logins.dat");
    if logins.exists() {
        std::fs::copy(&logins, dir.join("logins.dat")).unwrap();
        let c = CredentialVault::new(&dir);
        assert!(c.available, "C# password vault should open");
        println!("compat: {} saved logins", c.count());
    }
}

#[test]
fn credential_vault_dedupes_links_and_exports() {
    let dir = scratch("creds");
    let mut c = CredentialVault::new(&dir);
    c.save(login("one", "pw1")).unwrap();
    assert_eq!(
        c.import(vec![login("one", "pw1"), login("one", "pw2")], false)
            .unwrap(),
        1
    );
    assert_eq!(c.count(), 2);
    let blob = c.export(PASS).unwrap();
    let back = creds::decode_export(&blob, PASS).unwrap();
    assert_eq!(back.len(), 2);
    assert!(creds::decode_export(&blob, "not the password").is_err());
    let mut bad = login("x", "");
    bad.password.clear();
    assert!(c.save(bad).is_err());
    let mut off = login("web", "pw");
    off.website = "https://evil.example".into();
    assert!(c.save(off).is_err());
    assert!(!format!("{:?}", login("n", "hunter2")).contains("hunter2"));
}

#[test]
fn csv_import_marks_unknown_sites_and_rejects_ragged_rows() {
    let good = "name,login_uri,login_username,login_password,type\nr,https://www.roblox.com/login,u,p,login\nz,https://example.com,u2,p2,login\nn,,u3,p3,login\n";
    let plan = csv::read(good).unwrap();
    assert!(plan.rows[0].selected && !plan.rows[1].selected && !plan.rows[2].selected);
    assert!(csv::read("name,login_uri,login_username,login_password\na,b,c\n").is_err());
    assert!(csv::read("login_uri,login_uri,login_username,login_password\n").is_err());
}

#[test]
fn cookie_validation() {
    assert!(clean_cookie("short").is_err());
    assert!(clean_cookie(&format!("{}\r\nX: y", "a".repeat(30))).is_err());
    assert_eq!(
        clean_cookie(&format!(".ROBLOSECURITY={}; Path=/", "a".repeat(30))).unwrap(),
        "a".repeat(30)
    );
}

#[test]
fn api_token_check_is_exact() {
    let token = "a".repeat(64);
    assert!(authorized(&token, Some(&format!("Bearer {token}"))));
    assert!(!authorized(
        &token,
        Some(&format!("Bearer {}", "b".repeat(64)))
    ));
    assert!(!authorized(&token, Some(&token)));
    assert!(!authorized(&token, None));
    assert!(!authorized("", Some("Bearer ")));
}

#[test]
fn launch_targets_validate_and_escape() {
    let t = |p, j: &str, m: &str, u| LaunchTarget {
        place_id: p,
        job_id: j.into(),
        mode: m.into(),
        user_id: u,
    };
    assert!(t(1, "", "game", 0).validate().is_ok());
    assert!(t(0, "", "game", 0).validate().is_err());
    assert!(t(1, "", "game", 5).validate().is_err());
    assert!(t(0, "", "follow", 5).validate().is_ok());
    assert!(t(1, "", "follow", 5).validate().is_err());
    assert!(t(1, " ", "private", 0).validate().is_err());
    assert!(t(1, "", "other", 0).validate().is_err());
    assert!(
        t(1, "a&b c", "game", 0)
            .query("1")
            .unwrap()
            .contains("gameId=a%26b+c")
    );
}

#[test]
fn redaction_hides_longest_secret_first() {
    assert_eq!(
        redact("tok=abcdef and abc", &["abc", "abcdef"]),
        "tok=[redacted] and [redacted]"
    );
    assert_eq!(redact("nothing", &[""]), "nothing");
}

#[test]
fn legacy_json_and_orbit_backup_import() {
    let json = format!(
        "[{{\"UserID\":5,\"Username\":\"old\",\"SecurityToken\":\"{}\",\"Password\":\"pw\",\"Group\":\"G\"}}]",
        "t".repeat(30)
    );
    let data = legacy::read_contents(json.as_bytes(), "").unwrap();
    assert_eq!(data.accounts[0].group, "G");
    assert_eq!(data.logins[0].linked_user_id, Some(5));
    let dir = scratch("legacy");
    let mut v = Vault::new(&dir);
    let mut c = CredentialVault::new(&dir);
    let r = legacy::apply(&mut v, &mut c, data).unwrap();
    assert_eq!((r.accounts_added, r.passwords_added), (1, 1));
    assert!(legacy::read_contents(b"not an account file", "").is_err());
}

#[test]
fn merge_refuses_invalid_accounts_and_leaves_vault_unchanged() {
    let dir = scratch("merge");
    let mut v = Vault::new(&dir);
    let bad = Account {
        user_id: 0,
        username: "x".into(),
        security_token: "z".repeat(30),
        ..Account::default()
    };
    assert!(v.merge(vec![bad]).is_err());
    assert!(v.data.accounts.is_empty());
}

#[test]
#[ignore]
fn seed_scratch_vault() {
    let Some(dir) = std::env::var_os("ORBIT_SEED_DIR") else {
        return;
    };
    let mut v = Vault::new(std::path::Path::new(&dir));
    for (n, id) in [("fakeone", 1001i64), ("faketwo", 1002)] {
        v.data.accounts.push(Account {
            user_id: id,
            username: n.into(),
            display_name: n.into(),
            security_token: format!("_|WARNING:FAKE-{n}-{}", "x".repeat(40)).replace('|', "_"),
            ..Account::default()
        });
    }
    v.data.settings.api_token = "ab".repeat(32);
    v.data.settings.api_port = 17963;
    v.save().unwrap();
    println!(
        "ids: {}",
        v.data
            .accounts
            .iter()
            .map(|a| a.id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
}

#[test]
fn unicode_cookie_is_rejected_without_panicking() {
    for text in ["😀".repeat(8), "é".repeat(40), "中".repeat(20)] {
        assert!(clean_cookie(&text).is_err());
    }
}

#[test]
fn failed_removal_is_not_saved_on_exit() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = scratch("failed-remove");
    let mut vault = Vault::new(&dir);
    vault.data.accounts.push(Account::default());
    vault.save().unwrap();
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(vault.file())
        .unwrap();
    assert!(
        vault
            .change(|db| {
                db.accounts.clear();
                Ok(())
            })
            .is_err()
    );
    assert_eq!(vault.data.accounts.len(), 1);
    drop(lock);
    vault.save().unwrap();
    vault.load().unwrap();
    assert_eq!(vault.data.accounts.len(), 1);
}

#[test]
fn combined_import_persists_both_stores() {
    let dir = scratch("combined-import");
    let mut vault = Vault::new(&dir);
    let mut creds = CredentialVault::new(&dir);
    let data = legacy::ImportData {
        accounts: vec![Account {
            user_id: 42,
            username: "synthetic".into(),
            security_token: "fake-cookie-12345678901234567890".into(),
            ..Default::default()
        }],
        logins: vec![login("synthetic", "synthetic-password")],
        ..Default::default()
    };
    let result = legacy::apply(&mut vault, &mut creds, data).unwrap();
    assert_eq!((result.accounts_added, result.passwords_added), (1, 1));
    vault.load().unwrap();
    assert_eq!(vault.data.accounts[0].user_id, 42);
    assert_eq!(CredentialVault::new(&dir).count(), 1);
}

#[test]
fn blocked_password_rename_rolls_back_both_stores() {
    use std::os::windows::fs::OpenOptionsExt;
    for existing in [false, true] {
        let dir = scratch("blocked-import");
        let mut vault = Vault::new(&dir);
        if existing {
            vault.save().unwrap();
        }
        let before = std::fs::read(vault.file()).ok();
        let mut creds = CredentialVault::new(&dir);
        creds.save(login("original", "original-password")).unwrap();
        let path = dir.join("logins.dat");
        let passwords = std::fs::read(&path).unwrap();
        let _lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let data = legacy::ImportData {
            accounts: vec![Account {
                user_id: 42,
                username: "synthetic".into(),
                security_token: "fake-cookie-12345678901234567890".into(),
                ..Default::default()
            }],
            logins: vec![login("synthetic", "synthetic-password")],
        ..Default::default()
    };
        assert!(legacy::apply(&mut vault, &mut creds, data).is_err());
        assert_eq!(before, std::fs::read(vault.file()).ok());
        assert_eq!(passwords, std::fs::read(&path).unwrap());
        assert!(vault.data.accounts.is_empty());
        assert_eq!(creds.count(), 1);
    }
}

#[test]
fn password_import_is_validated_before_account_files_change() {
    let dir = scratch("invalid-password-import");
    let mut vault = Vault::new(&dir);
    let mut credentials = CredentialVault::new(&dir);
    let account = Account {
        user_id: 42,
        username: "synthetic".into(),
        security_token: "fake-cookie-12345678901234567890".into(),
        ..Default::default()
    };
    let data = legacy::ImportData {
        accounts: vec![account],
        logins: vec![login("synthetic", &"x".repeat(4097))],
        ..Default::default()
    };
    assert!(legacy::apply(&mut vault, &mut credentials, data).is_err());
    assert!(vault.data.accounts.is_empty());
    assert!(!vault.file().exists());
}

#[test]
fn unavailable_password_store_cannot_partially_import_accounts() {
    let dir = scratch("unavailable-password-import");
    let mut vault = Vault::new(&dir);
    vault.save().unwrap();
    let before = std::fs::read(vault.file()).unwrap();
    std::fs::write(dir.join("logins.dat"), b"damaged").unwrap();
    let mut credentials = CredentialVault::new(&dir);
    let account = Account {
        user_id: 42,
        username: "synthetic".into(),
        security_token: "fake-cookie-12345678901234567890".into(),
        ..Default::default()
    };
    assert!(
        legacy::apply(
            &mut vault,
            &mut credentials,
            legacy::ImportData {
                accounts: vec![account],
                logins: vec![login("synthetic", "synthetic-password")],
        ..Default::default()
    }
        )
        .is_err()
    );
    assert!(vault.data.accounts.is_empty());
    assert_eq!(before, std::fs::read(vault.file()).unwrap());
}

#[test]
fn private_server_invites_are_not_confused_with_share_codes() {
    use crate::launch::PrivateServerInput as Input;
    assert_eq!(
        Input::parse("12345678901234567890", 189707).unwrap(),
        Input::Link("12345678901234567890".into())
    );
    assert_eq!(
        Input::parse(
            "https://www.roblox.com/games/189707/name?privateServerLinkCode=12345678901234567890",
            189707
        )
        .unwrap(),
        Input::Link("12345678901234567890".into())
    );
    let code = "abcdef0123456789abcdef0123456789";
    assert_eq!(
        Input::parse(
            &format!("https://www.roblox.com/share?code={code}&type=Server"),
            189707
        )
        .unwrap(),
        Input::Share(code.into())
    );
    assert_eq!(
        Input::parse(code, 189707).unwrap(),
        Input::Share(code.into())
    );
    assert!(
        Input::parse(
            "https://www.roblox.com/games/9?privateServerLinkCode=12345678901234567890",
            189707
        )
        .is_err()
    );
    assert!(
        Input::parse(
            &format!("https://www.roblox.com/share?code={code}&type=ExperienceDetails"),
            189707
        )
        .is_err()
    );
    assert!(
        Input::parse(
            &format!("https://www.roblox.com.evil.example/share?code={code}&type=Server"),
            189707
        )
        .is_err()
    );
    assert!(
        Input::parse(
            &format!("https://www.roblox.com@evil.example/share?code={code}&type=Server"),
            189707
        )
        .is_err()
    );
    assert!(
        Input::parse(
            &format!("https://www.roblox.com/share?code={code}&code={code}&type=Server"),
            189707
        )
        .is_err()
    );
    assert!(Input::parse("12345678&request=RequestGame", 189707).is_err());
}
#[test]
fn private_launch_requires_resolved_access_and_preserves_account_launching() {
    use crate::launch::{PrivateServer, PrivateServerInput};
    let uuid = "11111111-1111-4111-8111-111111111111";
    assert_eq!(
        PrivateServerInput::parse(uuid, 189707).unwrap(),
        PrivateServerInput::Access(uuid.into())
    );
    let target = LaunchTarget {
        place_id: 189707,
        job_id: "12345678901234567890".into(),
        mode: "private".into(),
        user_id: 0,
    };
    assert!(target.query("track").is_err());
    let query = target
        .query_with_private(
            "track",
            Some(&PrivateServer {
                access_code: uuid.into(),
                link_code: "12345678901234567890".into(),
            }),
        )
        .unwrap();
    let params: std::collections::HashMap<_, _> = url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();
    assert_eq!(params["request"], "RequestPrivateGame");
    assert_eq!(params["accessCode"], uuid);
    assert_eq!(params["linkCode"], "12345678901234567890");
    assert_eq!(params["browserTrackerId"], "track");
}

#[test]
fn importing_a_backup_keeps_live_sessions_and_restores_the_library() {
    let account = |token: &str| Account {
        user_id: 9,
        username: "a".into(),
        security_token: token.repeat(30),
        ..Account::default()
    };
    let dir = scratch("restore");
    let mut vault = Vault::new(&dir);
    let mut creds = CredentialVault::new(&dir);
    let mut backup = Database {
        accounts: vec![account("o")],
        groups: vec!["G".into()],
        ..Database::default()
    };
    backup.settings.launch_delay = 20;
    backup.settings.api_enabled = true;
    let bytes = vault::encode_backup(&backup, PASS).unwrap();
    let mut import = |vault: &mut Vault| {
        let data = legacy::read_contents(&bytes, PASS).unwrap();
        legacy::apply(vault, &mut creds, data).unwrap();
    };
    import(&mut vault);
    assert_eq!(vault.data.groups, ["G"]);
    assert_eq!(vault.data.settings.launch_delay, 20);
    assert!(!vault.data.settings.api_enabled);

    vault.data.accounts[0].security_token = "n".repeat(30);
    vault.data.settings.launch_delay = 5;
    import(&mut vault);
    assert_eq!(vault.data.accounts[0].security_token, "n".repeat(30));
    assert_eq!(vault.data.settings.launch_delay, 5);

    vault.data.accounts[0].rt.status = "Needs login".into();
    import(&mut vault);
    assert_eq!(vault.data.accounts[0].security_token, "o".repeat(30));
}
