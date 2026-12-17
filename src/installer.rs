use std::fs;
use std::path::{Path, PathBuf};

/// Returns the destination directory where totp-reader executable will be installed for CLI use.
/// Windows: %USERPROFILE%\.totp-reader\bin
/// Unix: $HOME/.local/bin
pub fn get_cli_install_dir() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        let user_profile = std::env::var("USERPROFILE")
            .map_err(|_| "Could not find USERPROFILE environment variable".to_string())?;
        Ok(PathBuf::from(user_profile).join(".totp-reader").join("bin"))
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var("HOME")
            .map_err(|_| "Could not find HOME environment variable".to_string())?;
        Ok(PathBuf::from(home).join(".local").join("bin"))
    }
}

/// Copies the running executable to the CLI install directory.
pub fn install_binary_to_cli_dir() -> Result<PathBuf, String> {
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Failed to get current executable path: {e}"))?;

    let install_dir = get_cli_install_dir()?;
    fs::create_dir_all(&install_dir)
        .map_err(|e| format!("Failed to create install directory {:?}: {e}", install_dir))?;

    let file_name = current_exe
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new("totp-reader.exe"));
    let target_path = install_dir.join(file_name);

    // If target is the same as current_exe, no copy needed
    if current_exe != target_path {
        fs::copy(&current_exe, &target_path)
            .map_err(|e| format!("Failed to copy binary to {:?}: {e}", target_path))?;
    }

    Ok(target_path)
}

/// How the CLI install dir ended up on the user's PATH.
#[derive(Debug, PartialEq)]
pub enum PathSetup {
    /// PATH was changed; new terminals will pick it up. Holds where the change was made.
    Added(String),
    /// The directory was already on PATH, or the shell profile already adds it.
    AlreadyPresent,
}

/// Ensures the CLI install dir is in the user's PATH.
/// On Windows, modifies HKCU\Environment Path via PowerShell.
/// On macOS/Linux, appends a PATH line to the login shell's profile (e.g. ~/.zshrc).
pub fn add_dir_to_user_path(dir: &Path) -> Result<PathSetup, String> {
    #[cfg(windows)]
    {
        let dir_str = dir.to_str().ok_or("Invalid directory path encoding")?;
        // Check current User PATH via registry or env
        let output = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "$target = '{}'; \
                     $current = [Environment]::GetEnvironmentVariable('Path', [EnvironmentVariableTarget]::User); \
                     $paths = if ($current) {{ $current.Split(';') }} else {{ @() }}; \
                     if ($paths -contains $target) {{ \
                         Write-Output 'ALREADY_EXISTS' \
                     }} else {{ \
                         $newPath = if ($current) {{ $current.TrimEnd(';') + ';' + $target }} else {{ $target }}; \
                         [Environment]::SetEnvironmentVariable('Path', $newPath, [EnvironmentVariableTarget]::User); \
                         Write-Output 'ADDED' \
                     }}",
                    dir_str.replace('\'', "''")
                ),
            ])
            .output()
            .map_err(|e| format!("Failed to execute PowerShell to configure PATH: {e}"))?;

        let result = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if result.contains("ADDED") {
            Ok(PathSetup::Added("the Windows user environment".to_string()))
        } else if result.contains("ALREADY_EXISTS") {
            Ok(PathSetup::AlreadyPresent)
        } else {
            let err = String::from_utf8_lossy(&output.stderr);
            if !err.is_empty() {
                Err(format!("PowerShell error: {err}"))
            } else {
                Ok(PathSetup::AlreadyPresent)
            }
        }
    }
    #[cfg(not(windows))]
    {
        // Already on the PATH this process sees (e.g. run from a terminal)?
        if let Some(path_var) = std::env::var_os("PATH") {
            if std::env::split_paths(&path_var).any(|p| p == dir) {
                return Ok(PathSetup::AlreadyPresent);
            }
        }
        // Apps opened from Finder get launchd's minimal PATH, so the check above is not
        // enough: look at (and if needed, update) the shell profile itself.
        let home = std::env::var("HOME")
            .map_err(|_| "Could not find HOME environment variable".to_string())?;
        let shell = std::env::var("SHELL").unwrap_or_default();
        ensure_dir_in_shell_profile(Path::new(&home), &shell, dir)
    }
}

/// The profile file a shell reads for new terminals, the other files that may already set
/// PATH for it, and the line that puts `dir_expr` on PATH.
#[cfg(not(windows))]
fn shell_profile(home: &Path, shell: &str, dir_expr: &str) -> (PathBuf, Vec<PathBuf>, String) {
    let shell_name = Path::new(shell).file_name().and_then(|n| n.to_str()).unwrap_or("");
    // macOS has used zsh as the default login shell since Catalina.
    let shell_name = if shell_name.is_empty() && cfg!(target_os = "macos") { "zsh" } else { shell_name };
    let export_line = format!("export PATH=\"{dir_expr}:$PATH\"");
    let files = |names: &[&str]| names.iter().map(|n| home.join(n)).collect::<Vec<_>>();

    match shell_name {
        "zsh" => (
            home.join(".zshrc"),
            files(&[".zshenv", ".zprofile", ".zshrc", ".zlogin"]),
            export_line,
        ),
        "bash" => {
            // Terminal.app starts login shells, which read ~/.bash_profile, not ~/.bashrc.
            let target = if cfg!(target_os = "macos") { ".bash_profile" } else { ".bashrc" };
            (home.join(target), files(&[".bash_profile", ".bash_login", ".profile", ".bashrc"]), export_line)
        }
        "fish" => {
            let config = home.join(".config").join("fish").join("config.fish");
            (config.clone(), vec![config], format!("fish_add_path \"{dir_expr}\""))
        }
        _ => (home.join(".profile"), files(&[".profile"]), export_line),
    }
}

/// Appends a PATH line for `dir` to the shell profile unless one of the shell's startup
/// files already mentions it.
#[cfg(not(windows))]
fn ensure_dir_in_shell_profile(home: &Path, shell: &str, dir: &Path) -> Result<PathSetup, String> {
    // Write "$HOME/.local/bin" rather than the absolute path when possible.
    let (dir_expr, needle) = match dir.strip_prefix(home) {
        Ok(rel) => (format!("$HOME/{}", rel.display()), rel.display().to_string()),
        Err(_) => (dir.display().to_string(), dir.display().to_string()),
    };
    let (target, to_check, line) = shell_profile(home, shell, &dir_expr);

    let already = to_check.iter().any(|f| {
        fs::read_to_string(f).is_ok_and(|text| {
            text.lines().any(|l| {
                let l = l.trim();
                // Matches `export PATH=...`, zsh's `path+=(...)` and fish's `fish_add_path`.
                !l.starts_with('#') && l.contains(&needle) && l.to_ascii_lowercase().contains("path")
            })
        })
    });
    if already {
        return Ok(PathSetup::AlreadyPresent);
    }

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create {:?}: {e}", parent))?;
    }
    let existing = fs::read_to_string(&target).unwrap_or_default();
    let sep = if existing.is_empty() || existing.ends_with('\n') { "" } else { "\n" };
    let block = format!("{sep}\n# Added by totp-reader: put the totp-reader CLI on PATH\n{line}\n");

    use std::io::Write;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&target)
        .and_then(|mut f| f.write_all(block.as_bytes()))
        .map_err(|e| format!("Failed to update {:?}: {e}", target))?;

    Ok(PathSetup::Added(target.display().to_string()))
}

pub const AGENT_SKILL_CONTENT: &str = r#"---
name: totp-reader
description: "Retrieve 2FA / TOTP authentication codes for automated logins and API verifications using the local totp-reader CLI."
---

# TOTP Reader CLI

Use `totp-reader` to fetch 2FA/TOTP verification codes when performing automated logins or testing:

1. List available accounts (JSON format):
   ```bash
   totp-reader --list --json
   ```

2. Fetch current 6-digit TOTP code:
   ```bash
   totp-reader --code <issuer_or_account>
   ```

3. Copy directly to clipboard:
   ```bash
   totp-reader --copy <issuer_or_account>
   ```
"#;

/// Installs the agent skill to known agent skill locations:
/// 1. Antigravity / Gemini CLI: ~/.gemini/antigravity/skills/totp-reader/SKILL.md
/// 2. Claude Code: ~/.claude/skills/totp-reader/SKILL.md
/// 3. Local Workspace: .agents/skills/totp-reader/SKILL.md
pub fn install_agent_skills() -> Vec<PathBuf> {
    let mut installed_paths = Vec::new();

    let mut candidate_dirs: Vec<PathBuf> = Vec::new();

    // 1. User home dirs
    #[cfg(windows)]
    let home_opt = std::env::var("USERPROFILE").ok().map(PathBuf::from);
    #[cfg(not(windows))]
    let home_opt = std::env::var("HOME").ok().map(PathBuf::from);

    if let Some(home) = home_opt {
        // Antigravity global skills
        candidate_dirs.push(home.join(".gemini").join("antigravity").join("skills").join("totp-reader"));
        // Claude Code skills
        candidate_dirs.push(home.join(".claude").join("skills").join("totp-reader"));
    }

    // Local workspace .agents/skills
    candidate_dirs.push(PathBuf::from(".agents").join("skills").join("totp-reader"));

    for dir in candidate_dirs {
        if let Ok(_) = fs::create_dir_all(&dir) {
            let skill_file = dir.join("SKILL.md");
            if fs::write(&skill_file, AGENT_SKILL_CONTENT).is_ok() {
                installed_paths.push(skill_file);
            }
        }
    }

    installed_paths
}

/// Full all-in-one setup runner
pub fn perform_full_installation() -> Result<String, String> {
    let target_bin = install_binary_to_cli_dir()?;
    let path_setup = add_dir_to_user_path(target_bin.parent().unwrap_or(Path::new(".")))?;
    let skills = install_agent_skills();

    let mut msg = format!("Installed binary to {:?}.", target_bin);
    match path_setup {
        PathSetup::Added(place) => {
            msg.push_str(&format!(" Added to PATH (in {place}); open a new terminal to use it."));
        }
        PathSetup::AlreadyPresent => msg.push_str(" (Already in PATH)."),
    }

    if !skills.is_empty() {
        msg.push_str(&format!(" Registered Agent Skill in {} location(s).", skills.len()));
    }

    Ok(msg)
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "totp_test_home_{tag}_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_zsh_profile_gets_path_line_once() {
        let home = temp_home("zsh");
        let dir = home.join(".local").join("bin");
        fs::write(home.join(".zshrc"), "alias ll='ls -l'").unwrap();

        let first = ensure_dir_in_shell_profile(&home, "/bin/zsh", &dir).unwrap();
        assert_eq!(first, PathSetup::Added(home.join(".zshrc").display().to_string()));
        let second = ensure_dir_in_shell_profile(&home, "/bin/zsh", &dir).unwrap();
        assert_eq!(second, PathSetup::AlreadyPresent);

        let rc = fs::read_to_string(home.join(".zshrc")).unwrap();
        assert!(rc.starts_with("alias ll='ls -l'\n"));
        assert_eq!(rc.matches("export PATH=\"$HOME/.local/bin:$PATH\"").count(), 1);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn test_existing_path_entry_in_other_startup_file_is_respected() {
        let home = temp_home("zprofile");
        let dir = home.join(".local").join("bin");
        fs::write(home.join(".zprofile"), "path+=(~/.local/bin)\n").unwrap();

        let res = ensure_dir_in_shell_profile(&home, "/bin/zsh", &dir).unwrap();
        assert_eq!(res, PathSetup::AlreadyPresent);
        assert!(!home.join(".zshrc").exists());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn test_commented_out_entry_does_not_count() {
        let home = temp_home("comment");
        let dir = home.join(".local").join("bin");
        fs::write(home.join(".zshrc"), "# export PATH=\"$HOME/.local/bin:$PATH\"\n").unwrap();

        let res = ensure_dir_in_shell_profile(&home, "/bin/zsh", &dir).unwrap();
        assert!(matches!(res, PathSetup::Added(_)));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn test_fish_uses_fish_add_path() {
        let home = temp_home("fish");
        let dir = home.join(".local").join("bin");

        let res = ensure_dir_in_shell_profile(&home, "/opt/homebrew/bin/fish", &dir).unwrap();
        let config = home.join(".config").join("fish").join("config.fish");
        assert_eq!(res, PathSetup::Added(config.display().to_string()));
        let text = fs::read_to_string(&config).unwrap();
        assert!(text.contains("fish_add_path \"$HOME/.local/bin\""));
        let _ = fs::remove_dir_all(&home);
    }
}
