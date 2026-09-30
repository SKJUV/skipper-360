use crate::config::ConfigManager;
use crate::keyring::KeyringManager;
use crate::types::OperatingMode;
use secrecy::SecretString;
use std::fs;
use std::os::unix::fs::PermissionsExt;

#[derive(Debug, Clone)]
pub struct DiagnosticItem {
    pub name: &'static str,
    pub status: bool,
    /// Un échec critique fait sortir `skipper doctor` avec le code 1.
    pub critical: bool,
    pub details: String,
}

pub struct DiagnosticReport {
    pub items: Vec<DiagnosticItem>,
}

pub fn socket_mode_is_owner_only(mode: u32) -> bool {
    mode & 0o777 == 0o600
}

pub fn parse_dumpable(status: &str) -> Option<u32> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Dumpable:") {
            return rest.trim().parse().ok();
        }
    }
    None
}

impl DiagnosticReport {
    pub fn run() -> Self {
        let mut items = Vec::new();

        match ConfigManager::new() {
            Ok(manager) => match manager.load() {
                Ok(config) => {
                    items.push(DiagnosticItem {
                        name: "Fichier de configuration",
                        status: true,
                        critical: true,
                        details: format!("Config OK à {}", manager.config_path().display()),
                    });
                    let details = match config.general.mode {
                        OperatingMode::Silent => {
                            "Silent (opt-in, injection sans confirmation de session)".to_string()
                        }
                        OperatingMode::Standard => {
                            "Standard (confirmation une fois par terminal)".to_string()
                        }
                    };
                    items.push(DiagnosticItem {
                        name: "Mode d'injection",
                        status: true,
                        critical: false,
                        details,
                    });
                }
                Err(e) => items.push(DiagnosticItem {
                    name: "Fichier de configuration",
                    status: false,
                    critical: true,
                    details: format!("Erreur de lecture : {}", e),
                }),
            },
            Err(e) => items.push(DiagnosticItem {
                name: "Fichier de configuration",
                status: false,
                critical: true,
                details: format!("Répertoire inatteignable : {}", e),
            }),
        }

        let dummy_key = "doctor_health_check";
        let test_secret = SecretString::from("doctor_test");

        match KeyringManager::store_whitelist_password(dummy_key, &test_secret) {
            Ok(_) => {
                let _ = KeyringManager::delete_whitelist_password(dummy_key);
                items.push(DiagnosticItem {
                    name: "Trousseau de clés (Keyring)",
                    status: true,
                    critical: true,
                    details: "Backend OS Keyring fonctionnel (Secret Service / KWallet)".into(),
                });
            }
            Err(e) => items.push(DiagnosticItem {
                name: "Trousseau de clés (Keyring)",
                status: false,
                critical: true,
                details: format!("Backend Keyring illisible : {}", e),
            }),
        }

        if let Some(base_dir) = dirs::config_dir() {
            let runtime = base_dir.join("skipper360");
            let socket_path = runtime.join("skipper.sock");
            if socket_path.exists() {
                match fs::metadata(&socket_path) {
                    Ok(meta) => {
                        let mode = meta.permissions().mode();
                        let ok = socket_mode_is_owner_only(mode);
                        items.push(DiagnosticItem {
                            name: "Socket IPC Daemon",
                            status: ok,
                            critical: true,
                            details: format!(
                                "mode {:o} sur {}",
                                mode & 0o777,
                                socket_path.display()
                            ),
                        });
                    }
                    Err(e) => items.push(DiagnosticItem {
                        name: "Socket IPC Daemon",
                        status: false,
                        critical: true,
                        details: format!("Métadonnées illisibles : {}", e),
                    }),
                }

                let pid_path = runtime.join("skipper.pid");
                match fs::read_to_string(&pid_path) {
                    Ok(raw) => match raw.trim().parse::<u32>() {
                        Ok(pid) => match fs::read_to_string(format!("/proc/{pid}/status")) {
                            Ok(status) => match parse_dumpable(&status) {
                                Some(0) => items.push(DiagnosticItem {
                                    name: "Dumpable du daemon",
                                    status: true,
                                    critical: true,
                                    details: format!("PID {pid} Dumpable=0"),
                                }),
                                Some(value) => items.push(DiagnosticItem {
                                    name: "Dumpable du daemon",
                                    status: false,
                                    critical: true,
                                    details: format!("PID {pid} Dumpable={value}"),
                                }),
                                None => items.push(DiagnosticItem {
                                    name: "Dumpable du daemon",
                                    status: false,
                                    critical: true,
                                    details: format!("PID {pid} : champ Dumpable absent"),
                                }),
                            },
                            Err(e) => items.push(DiagnosticItem {
                                name: "Dumpable du daemon",
                                status: false,
                                critical: true,
                                details: format!("PID {pid} illisible : {e}"),
                            }),
                        },
                        Err(_) => items.push(DiagnosticItem {
                            name: "Dumpable du daemon",
                            status: false,
                            critical: true,
                            details: "Fichier PID invalide".into(),
                        }),
                    },
                    Err(_) => items.push(DiagnosticItem {
                        name: "Dumpable du daemon",
                        status: false,
                        critical: false,
                        details: "PID absent, daemon arrêté".into(),
                    }),
                }
            } else {
                items.push(DiagnosticItem {
                    name: "Socket IPC Daemon",
                    status: false,
                    critical: true,
                    details: "Socket absent ou mode non vérifiable (daemon arrêté)".into(),
                });
            }
        }

        #[cfg(target_os = "linux")]
        items.push(DiagnosticItem {
            name: "Système d'exploitation",
            status: true,
            critical: false,
            details: "Plateforme Linux POSIX compatible PTY".into(),
        });

        Self { items }
    }

    pub fn has_critical_failure(&self) -> bool {
        self.items.iter().any(|item| item.critical && !item.status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_socket_owner_only() {
        assert!(socket_mode_is_owner_only(0o100600));
        assert!(!socket_mode_is_owner_only(0o100660));
    }

    #[test]
    fn lit_le_champ_dumpable() {
        let status = "Name:\tskipperd\nDumpable:\t0\n";
        assert_eq!(parse_dumpable(status), Some(0));
        assert_eq!(parse_dumpable("Dumpable:\t1\n"), Some(1));
        assert_eq!(parse_dumpable("Name:\tx\n"), None);
    }
}
