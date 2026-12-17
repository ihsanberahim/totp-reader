use crate::qr::{scan_qr_from_file, scan_qr_from_rgba};
use crate::storage::{delete_account_by_filter, load_accounts, upsert_account};
use crate::totp::{Algorithm, TotpAccount};
use arboard::Clipboard;
use std::io::{self, Write};
use std::thread;
use std::time::Duration;

pub fn handle_cli_args(args: &[String]) -> bool {
    if args.is_empty() {
        return false;
    }

    let first = args[0].as_str();
    match first {
        "--help" | "-h" | "help" | "/?" | "/h" => {
            print_help();
            true
        }
        "--code" | "-c" | "code" => {
            let filter = args.get(1).map(|s| s.as_str());
            print_code(filter);
            true
        }
        "--copy" | "copy" => {
            let filter = args.get(1).map(|s| s.as_str());
            copy_code(filter);
            true
        }
        "--watch" | "-w" | "watch" => {
            let filter = args.get(1).map(|s| s.as_str());
            watch_loop(filter);
            true
        }
        "--list" | "-l" | "list" => {
            let is_json = args.iter().any(|a| a == "--json");
            list_accounts(is_json);
            true
        }
        "--install" | "install" => {
            match crate::installer::perform_full_installation() {
                Ok(msg) => println!("Success: {msg}"),
                Err(e) => {
                    eprintln!("Installation error: {e}");
                    std::process::exit(1);
                }
            }
            true
        }
        "--paste" | "--clipboard" | "paste" | "clipboard" => {
            paste_from_clipboard();
            true
        }
        "--scan" | "-s" | "scan" => {
            if let Some(path) = args.get(1) {
                scan_and_add(path);
            } else {
                eprintln!("Error: Please provide an image file path to scan.");
                eprintln!("Usage: totp-reader --scan <path-to-image>");
            }
            true
        }
        "--add" | "-a" | "add" => {
            if args.len() >= 4 {
                let issuer = &args[1];
                let account = &args[2];
                let secret = &args[3];
                add_manual(issuer, account, secret);
            } else {
                eprintln!("Error: Missing arguments for --add.");
                eprintln!("Usage: totp-reader --add <issuer> <account_name> <secret>");
            }
            true
        }
        "--delete" | "-d" | "delete" | "rm" => {
            if let Some(target) = args.get(1) {
                delete_target(target);
            } else {
                eprintln!("Error: Please specify account index (#) or name to delete.");
                eprintln!("Usage: totp-reader --delete <name|index>");
            }
            true
        }
        _ => {
            // Check if argument is a path to an image directly: e.g. totp-reader qr.png
            if std::path::Path::new(first).exists() {
                scan_and_add(first);
                return true;
            }
            false
        }
    }
}

fn print_help() {
    println!("TOTP Reader - Modern Desktop & CLI Two-Factor Authenticator");
    println!("============================================================");
    println!("Usage:");
    println!("  totp-reader                           Launch the graphical user interface (GUI)");
    println!("  totp-reader -c, --code [filter|#]     Print the current TOTP code to stdout");
    println!("  totp-reader --copy [filter|#]         Copy current TOTP code to the system clipboard");
    println!("  totp-reader -w, --watch [filter|#]    Live terminal countdown and TOTP display");
    println!("  totp-reader -l, --list [--json]       List all saved accounts (optional JSON output)");
    println!("  totp-reader --install                 Install CLI to User PATH & register Agent Skills");
    println!("  totp-reader --paste                   Scan QR image or otpauth URL from clipboard");
    println!("  totp-reader -s, --scan <img.png>      Scan QR code from image and save account");
    println!("  totp-reader -a, --add <iss> <acc> <sec> Add secret manually");
    println!("  totp-reader -d, --delete <filter|#>   Delete account by name or index");
    println!("  totp-reader -h, --help                Show this help information");
}

fn print_code(filter: Option<&str>) {
    let accounts = load_accounts();
    if accounts.is_empty() {
        eprintln!("No accounts found. Use --scan, --paste, or GUI to add an account.");
        std::process::exit(1);
    }

    let acc = match find_account(&accounts, filter) {
        Some(a) => a,
        None => {
            eprintln!("Account not found matching: {:?}", filter);
            std::process::exit(1);
        }
    };

    match acc.generate_current() {
        Ok((code, _rem, _)) => {
            println!("{}", code);
        }
        Err(e) => {
            eprintln!("Error generating TOTP: {e}");
            std::process::exit(1);
        }
    }
}

fn copy_code(filter: Option<&str>) {
    let accounts = load_accounts();
    if accounts.is_empty() {
        eprintln!("No accounts found. Use --scan, --paste, or GUI to add an account.");
        std::process::exit(1);
    }

    let acc = match find_account(&accounts, filter) {
        Some(a) => a,
        None => {
            eprintln!("Account not found matching: {:?}", filter);
            std::process::exit(1);
        }
    };

    match acc.generate_current() {
        Ok((code, rem, _)) => {
            match Clipboard::new().and_then(|mut cb| cb.set_text(&code)) {
                Ok(_) => {
                    println!("Copied {} code '{}' to clipboard (valid for {}s)", acc.issuer, code, rem);
                }
                Err(e) => {
                    eprintln!("Failed to copy to clipboard: {e}");
                    println!("Code: {}", code);
                }
            }
        }
        Err(e) => {
            eprintln!("Error generating TOTP: {e}");
            std::process::exit(1);
        }
    }
}

fn list_accounts(json_format: bool) {
    let accounts = load_accounts();
    if json_format {
        #[derive(serde::Serialize)]
        struct AccountJson {
            id: String,
            issuer: String,
            account_name: String,
            code: Option<String>,
            remaining_seconds: Option<u64>,
            period: u64,
            digits: u32,
        }

        let list: Vec<AccountJson> = accounts
            .iter()
            .map(|a| {
                let (code, rem) = match a.generate_current() {
                    Ok((c, r, _)) => (Some(c), Some(r)),
                    Err(_) => (None, None),
                };
                AccountJson {
                    id: a.id.clone(),
                    issuer: a.issuer.clone(),
                    account_name: a.account_name.clone(),
                    code,
                    remaining_seconds: rem,
                    period: a.period,
                    digits: a.digits,
                }
            })
            .collect();

        if let Ok(json) = serde_json::to_string_pretty(&list) {
            println!("{json}");
        }
        return;
    }

    if accounts.is_empty() {
        println!("No accounts saved.");
        return;
    }

    println!("Saved Accounts ({}):", accounts.len());
    println!("{:<4} {:<20} {:<20} {:<10} {:<6}", "#", "Issuer", "Account", "Code", "Rem");
    println!("{}", "-".repeat(66));

    for (i, acc) in accounts.iter().enumerate() {
        match acc.generate_current() {
            Ok((code, rem, _)) => {
                let formatted = TotpAccount::format_code_display(&code);
                println!(
                    "{:<4} {:<20} {:<20} {:<10} {:<6}",
                    i + 1,
                    truncate(&acc.issuer, 18),
                    truncate(&acc.account_name, 18),
                    formatted,
                    format!("{}s", rem)
                );
            }
            Err(e) => {
                println!("{:<4} {:<20} {:<20} Error: {}", i + 1, acc.issuer, acc.account_name, e);
            }
        }
    }
}

fn watch_loop(filter: Option<&str>) {
    let accounts = load_accounts();
    if accounts.is_empty() {
        eprintln!("No accounts found.");
        return;
    }

    let acc = match find_account(&accounts, filter) {
        Some(a) => a.clone(),
        None => {
            eprintln!("Account not found.");
            return;
        }
    };

    println!("Watching TOTP for {} ({}) - Press Ctrl+C to exit", acc.issuer, acc.account_name);
    loop {
        match acc.generate_current() {
            Ok((code, rem, _)) => {
                let formatted = TotpAccount::format_code_display(&code);
                let bar_len: usize = 20;
                let filled = ((rem as f32 / acc.period as f32) * bar_len as f32).round() as usize;
                let empty = bar_len.saturating_sub(filled);
                let bar = format!("[{}{}]", "=".repeat(filled), " ".repeat(empty));

                print!("\rTOTP: {}  {} {:>2}s remaining   ", formatted, bar, rem);
                let _ = io::stdout().flush();
            }
            Err(e) => {
                eprintln!("\nError: {e}");
                break;
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
}

fn scan_and_add(path: &str) {
    println!("Scanning QR code from: {}", path);
    match scan_qr_from_file(path) {
        Ok(otpauth) => {
            println!("Decoded URI: {}", otpauth);
            match TotpAccount::from_otpauth_url(&otpauth) {
                Ok(new_acc) => {
                    match upsert_account(new_acc.clone()) {
                        Ok((is_update, _)) => {
                            if is_update {
                                println!("Updated existing account: {} ({})", new_acc.issuer, new_acc.account_name);
                            } else {
                                println!("Added new account: {} ({})", new_acc.issuer, new_acc.account_name);
                            }
                            if let Ok((code, rem, _)) = new_acc.generate_current() {
                                println!("Current Code: {} (valid for {}s)", TotpAccount::format_code_display(&code), rem);
                            }
                        }
                        Err(e) => {
                            eprintln!("Failed to save account: {e}");
                        }
                    }
                }
                Err(e) => {
                    eprintln!("Failed to parse TOTP URI: {e}");
                }
            }
        }
        Err(e) => {
            eprintln!("Failed to scan QR code: {e}");
        }
    }
}

fn paste_from_clipboard() {
    let mut cb = match Clipboard::new() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to access clipboard: {e}");
            return;
        }
    };

    // 1. Try reading clipboard image (e.g. from Win+Shift+S on Windows, Cmd+Ctrl+Shift+4 on macOS)
    if let Ok(img) = cb.get_image() {
        println!("Detected image in clipboard ({}x{})...", img.width, img.height);
        match scan_qr_from_rgba(img.width as u32, img.height as u32, &img.bytes) {
            Ok(otpauth) => {
                println!("Decoded URI from clipboard image: {}", otpauth);
                match TotpAccount::from_otpauth_url(&otpauth) {
                    Ok(new_acc) => {
                        match upsert_account(new_acc.clone()) {
                            Ok((is_update, _)) => {
                                if is_update {
                                    println!("Updated existing account: {} ({})", new_acc.issuer, new_acc.account_name);
                                } else {
                                    println!("Added new account: {} ({})", new_acc.issuer, new_acc.account_name);
                                }
                                if let Ok((code, rem, _)) = new_acc.generate_current() {
                                    println!("Current Code: {} (valid for {}s)", TotpAccount::format_code_display(&code), rem);
                                }
                            }
                            Err(e) => eprintln!("Failed to save account: {e}"),
                        }
                        return;
                    }
                    Err(e) => {
                        eprintln!("Failed to parse TOTP URI from clipboard image: {e}");
                        return;
                    }
                }
            }
            Err(e) => {
                eprintln!("Could not find QR code in clipboard image: {e}");
            }
        }
    }

    // 2. Try reading clipboard text (e.g. copied otpauth:// URI)
    if let Ok(text) = cb.get_text() {
        let trimmed = text.trim();
        if trimmed.starts_with("otpauth://") {
            println!("Detected otpauth URI in clipboard: {}", trimmed);
            match TotpAccount::from_otpauth_url(trimmed) {
                Ok(new_acc) => {
                    match upsert_account(new_acc.clone()) {
                        Ok((is_update, _)) => {
                            if is_update {
                                println!("Updated existing account: {} ({})", new_acc.issuer, new_acc.account_name);
                            } else {
                                println!("Added new account: {} ({})", new_acc.issuer, new_acc.account_name);
                            }
                            if let Ok((code, rem, _)) = new_acc.generate_current() {
                                println!("Current Code: {} (valid for {}s)", TotpAccount::format_code_display(&code), rem);
                            }
                        }
                        Err(e) => eprintln!("Failed to save account: {e}"),
                    }
                    return;
                }
                Err(e) => eprintln!("Failed to parse otpauth URL from clipboard: {e}"),
            }
        }
    }

    eprintln!("No QR code image or otpauth URL found in clipboard.");
}

fn add_manual(issuer: &str, account: &str, secret: &str) {
    match TotpAccount::new(issuer, account, secret, 6, 30, Algorithm::SHA1) {
        Ok(new_acc) => match upsert_account(new_acc.clone()) {
            Ok((is_update, _)) => {
                if is_update {
                    println!("Updated account: {} ({})", issuer, account);
                } else {
                    println!("Account {} ({}) added successfully!", issuer, account);
                }
                if let Ok((code, rem, _)) = new_acc.generate_current() {
                    println!("Current Code: {} (valid for {}s)", TotpAccount::format_code_display(&code), rem);
                }
            }
            Err(e) => eprintln!("Failed to save account: {e}"),
        },
        Err(e) => {
            eprintln!("Invalid secret or account configuration: {e}");
        }
    }
}

fn delete_target(target: &str) {
    match delete_account_by_filter(target) {
        Ok(Some(removed)) => {
            println!("Successfully removed account: {} ({})", removed.issuer, removed.account_name);
        }
        Ok(None) => {
            eprintln!("No account found matching: '{}'", target);
            eprintln!("Use 'totp-reader --list' to view available accounts.");
        }
        Err(e) => {
            eprintln!("Failed to delete account: {e}");
        }
    }
}

fn find_account<'a>(accounts: &'a [TotpAccount], filter: Option<&str>) -> Option<&'a TotpAccount> {
    if let Some(f) = filter {
        let f_lower = f.to_lowercase();
        // Support index lookup: "1", "#1"
        let num_str = f_lower.trim_start_matches('#');
        if let Ok(idx) = num_str.parse::<usize>() {
            if idx >= 1 && idx <= accounts.len() {
                return Some(&accounts[idx - 1]);
            }
        }
        accounts.iter().find(|a| {
            a.issuer.to_lowercase().contains(&f_lower)
                || a.account_name.to_lowercase().contains(&f_lower)
        })
    } else {
        accounts.first()
    }
}

fn truncate(s: &str, max_len: usize) -> String {
    if s.chars().count() > max_len {
        format!("{}...", s.chars().take(max_len - 3).collect::<String>())
    } else {
        s.to_string()
    }
}
