use crate::errors::{Result, SkipperError};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GrantRecord {
    tty: String,
    expires_at: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct GrantFile {
    grants: Vec<GrantRecord>,
}

/// Durée de la confirmation de session. `0` vaut 15 minutes.
pub fn grant_ttl_secs(timeout_seconds: u32) -> u64 {
    if timeout_seconds == 0 {
        900
    } else {
        u64::from(timeout_seconds)
    }
}

pub fn store_path() -> Result<PathBuf> {
    if let Ok(path) = std::env::var("SKIPPER_GRANT_FILE") {
        return Ok(PathBuf::from(path));
    }
    let base = dirs::config_dir().ok_or_else(|| {
        SkipperError::Config("Impossible de localiser le répertoire config".into())
    })?;
    Ok(base.join("skipper360").join("session-grants.json"))
}

pub fn current_tty() -> Option<String> {
    let file = fs::File::open("/dev/tty").ok()?;
    nix::unistd::ttyname(&file)
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load(path: &Path) -> GrantFile {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save(path: &Path, file: &GrantFile) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text =
        serde_json::to_string(file).map_err(|e| SkipperError::Serialization(e.to_string()))?;
    fs::write(path, text)?;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    Ok(())
}

pub fn issue_at(path: &Path, tty: &str, ttl_secs: u64) -> Result<()> {
    let mut file = load(path);
    let expires_at = now_secs().saturating_add(ttl_secs);
    file.grants.retain(|grant| grant.tty != tty);
    file.grants.push(GrantRecord {
        tty: tty.to_string(),
        expires_at,
    });
    save(path, &file)
}

pub fn has_grant_at(path: &Path, tty: &str) -> bool {
    let now = now_secs();
    load(path)
        .grants
        .iter()
        .any(|grant| grant.tty == tty && grant.expires_at > now)
}

pub fn has_grant(tty: &str) -> bool {
    store_path()
        .map(|path| has_grant_at(&path, tty))
        .unwrap_or(false)
}

pub fn issue(tty: &str, ttl_secs: u64) -> Result<()> {
    issue_at(&store_path()?, tty, ttl_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grant_valide_puis_expire() {
        let dir = std::env::temp_dir().join(format!("skipper-grant-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("grants.json");
        issue_at(&path, "/dev/pts/9", 60).unwrap();
        assert!(has_grant_at(&path, "/dev/pts/9"));
        assert!(!has_grant_at(&path, "/dev/pts/3"));

        let mut file = load(&path);
        file.grants[0].expires_at = 1;
        save(&path, &file).unwrap();
        assert!(!has_grant_at(&path, "/dev/pts/9"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ttl_zero_vaut_quinze_minutes() {
        assert_eq!(grant_ttl_secs(0), 900);
        assert_eq!(grant_ttl_secs(10), 10);
    }
}
