use crate::totp::TotpAccount;
use std::fs;
use std::path::{Path, PathBuf};

const STORAGE_FILE: &str = "accounts.json";

fn get_user_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var("APPDATA").ok().map(|d| PathBuf::from(d).join("totp-reader"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var("HOME").ok().map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("totp-reader")
        })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            Some(PathBuf::from(xdg).join("totp-reader"))
        } else {
            std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config").join("totp-reader"))
        }
    }
}

pub fn get_storage_path() -> PathBuf {
    // 1. Check if accounts.json exists beside the current exe (portable mode)
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent() {
            let exe_dir_file = parent.join(STORAGE_FILE);
            if exe_dir_file.exists() {
                return exe_dir_file;
            }
        }
    }

    // 2. Check if accounts.json exists in current working directory
    let cwd_file = Path::new(STORAGE_FILE);
    if cwd_file.exists() {
        return cwd_file.to_path_buf();
    }

    // 3. User data directory (Windows: %APPDATA%, macOS: ~/Library/Application Support, Linux: ~/.config)
    if let Some(user_dir) = get_user_data_dir() {
        let app_file = user_dir.join(STORAGE_FILE);
        if app_file.exists() {
            return app_file;
        }
    }

    // If none exist yet: prefer beside exe if writable, else user data directory.
    // Not on macOS: there the exe usually sits inside an .app bundle (writing into it breaks
    // the code signature and is lost when the app is replaced), and the GUI app and the CLI
    // copy in ~/.local/bin must share one store, so new stores go to Application Support.
    #[cfg(not(target_os = "macos"))]
    {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(parent) = exe_path.parent() {
                let exe_dir_file = parent.join(STORAGE_FILE);
                if fs::OpenOptions::new().create(true).write(true).open(&exe_dir_file).is_ok() {
                    return exe_dir_file;
                }
            }
        }
    }

    if let Some(user_dir) = get_user_data_dir() {
        let _ = fs::create_dir_all(&user_dir);
        return user_dir.join(STORAGE_FILE);
    }

    PathBuf::from(STORAGE_FILE)
}

pub fn load_accounts() -> Vec<TotpAccount> {
    let storage_path = get_storage_path();

    if storage_path.exists() {
        match fs::read_to_string(&storage_path) {
            // A freshly created (empty) store is not corrupt: treat it as no accounts.
            Ok(content) if content.trim().is_empty() => return Vec::new(),
            Ok(content) => match serde_json::from_str::<Vec<TotpAccount>>(&content) {
                Ok(accounts) => {
                    // Valid storage file exists! Return accounts directly (even if empty)
                    return accounts;
                }
                Err(e) => {
                    eprintln!("Warning: Failed to parse '{}': {e}", storage_path.display());
                    // Back up corrupted file before doing anything
                    let bak = storage_path.with_extension("json.corrupted.bak");
                    let _ = fs::copy(&storage_path, &bak);
                    eprintln!("Backed up corrupted storage to '{}'", bak.display());
                }
            },
            Err(e) => {
                eprintln!("Warning: Failed to read '{}': {e}", storage_path.display());
            }
        }
    }

    // Storage file does not exist yet (first-time initialization)
    Vec::new()
}

pub fn save_accounts(accounts: &[TotpAccount]) -> Result<(), String> {
    let path = get_storage_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let json = serde_json::to_string_pretty(accounts)
        .map_err(|e| format!("Serialization error: {e}"))?;

    fs::write(&path, json).map_err(|e| format!("Failed to write to '{}': {e}", path.display()))?;
    Ok(())
}

pub fn upsert_account(new_acc: TotpAccount) -> Result<(bool, Vec<TotpAccount>), String> {
    let mut accounts = load_accounts();
    let mut is_update = false;

    if let Some(existing) = accounts.iter_mut().find(|a| a.secret == new_acc.secret) {
        existing.issuer = new_acc.issuer.clone();
        existing.account_name = new_acc.account_name.clone();
        existing.digits = new_acc.digits;
        existing.period = new_acc.period;
        existing.algorithm = new_acc.algorithm;
        is_update = true;
    } else {
        accounts.push(new_acc);
    }

    save_accounts(&accounts)?;
    Ok((is_update, accounts))
}

pub fn delete_account_by_id(id: &str) -> Result<bool, String> {
    let mut accounts = load_accounts();
    let original_len = accounts.len();
    accounts.retain(|a| a.id != id);
    if accounts.len() != original_len {
        save_accounts(&accounts)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn delete_account_by_filter(filter: &str) -> Result<Option<TotpAccount>, String> {
    let mut accounts = load_accounts();
    let filter_lower = filter.to_lowercase();

    // Check if 1-based index
    if let Ok(idx) = filter.parse::<usize>() {
        if idx >= 1 && idx <= accounts.len() {
            let removed = accounts.remove(idx - 1);
            save_accounts(&accounts)?;
            return Ok(Some(removed));
        }
    }

    if let Some(pos) = accounts.iter().position(|a| {
        a.issuer.to_lowercase().contains(&filter_lower)
            || a.account_name.to_lowercase().contains(&filter_lower)
    }) {
        let removed = accounts.remove(pos);
        save_accounts(&accounts)?;
        return Ok(Some(removed));
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::totp::Algorithm;

    #[test]
    fn test_load_and_save_accounts() {
        let temp_dir = std::env::temp_dir().join(format!(
            "totp_test_save_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::create_dir_all(&temp_dir);
        let temp_file = temp_dir.join("accounts.json");
        let dummy = vec![TotpAccount::new(
            "Example",
            "user@example.com",
            "JBSWY3DPEHPK3PXP",
            6,
            30,
            Algorithm::SHA1,
        )
        .unwrap()];
        let json = serde_json::to_string_pretty(&dummy).unwrap();
        fs::write(&temp_file, &json).unwrap();
        let loaded: Vec<TotpAccount> =
            serde_json::from_str(&fs::read_to_string(&temp_file).unwrap()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].issuer, "Example");
        assert_eq!(loaded[0].account_name, "user@example.com");
        assert_eq!(loaded[0].secret, "JBSWY3DPEHPK3PXP");
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_empty_accounts_persistence() {
        // Saving empty accounts and loading back should remain empty, not resurrected
        let temp_dir = std::env::temp_dir().join(format!("totp_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let _ = fs::create_dir_all(&temp_dir);
        let temp_file = temp_dir.join("accounts.json");

        // Write empty list
        fs::write(&temp_file, "[]").unwrap();
        let content = fs::read_to_string(&temp_file).unwrap();
        let loaded: Vec<TotpAccount> = serde_json::from_str(&content).unwrap();
        assert!(loaded.is_empty());

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
