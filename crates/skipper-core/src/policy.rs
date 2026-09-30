use crate::types::{MatchMode, OperatingMode, WhitelistEntry};

/// Décision d'injection. `result` est un code fixe, jamais un extrait de terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyDecision {
    pub inject: bool,
    pub rule: String,
    pub result: &'static str,
}

/// Construit le détail d'audit : règle de whitelist et code de résultat.
/// Aucun secret et aucun extrait de PTY.
pub fn decision_details(rule: &str, result: &str) -> String {
    format!("regle={} resultat={}", sanitize_rule(rule), result)
}

fn sanitize_rule(rule: &str) -> String {
    rule.split_whitespace()
        .map(|tok| {
            let lower = tok.to_ascii_lowercase();
            if lower.contains("password")
                || lower.contains("passwd")
                || lower.contains("secret")
                || (lower.starts_with("-p") && lower.len() > 2)
            {
                "[REDACTED]"
            } else {
                tok
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Variantes d'une commande observée (sudo, chemin absolu, forme canonique ssh).
pub fn expand_candidates(command: &str, canonical: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let push = |out: &mut Vec<String>, value: String| {
        if !value.is_empty() && !out.iter().any(|e| e == &value) {
            out.push(value);
        }
    };

    let trimmed = command.trim();
    push(&mut out, trimmed.to_string());
    if let Some(canonical) = canonical {
        push(&mut out, canonical.trim().to_string());
    }
    if let Some(rest) = trimmed.strip_prefix("sudo ") {
        push(&mut out, rest.trim().to_string());
    }

    let mut parts = trimmed.split_whitespace();
    if let Some(argv0) = parts.next() {
        let args: Vec<&str> = parts.collect();
        if let Some(base) = argv0.rsplit('/').next() {
            if base != argv0 {
                let mut rebuilt = base.to_string();
                if !args.is_empty() {
                    rebuilt.push(' ');
                    rebuilt.push_str(&args.join(" "));
                }
                push(&mut out, rebuilt.clone());
                push(&mut out, format!("sudo {rebuilt}"));
            }
        }
    }

    out
}

fn entry_matches(entry: &WhitelistEntry, candidate: &str) -> bool {
    if entry.is_expired() {
        return false;
    }
    match entry.match_mode {
        MatchMode::Exact => candidate == entry.command,
        MatchMode::Prefix => {
            candidate == entry.command
                || candidate
                    .strip_prefix(&entry.command)
                    .is_some_and(|rest| rest.starts_with(' ') || entry.command.ends_with(' '))
        }
    }
}

pub fn matching_entry<'a>(
    command: &str,
    canonical: Option<&str>,
    entries: &'a [WhitelistEntry],
) -> Option<&'a WhitelistEntry> {
    let candidates = expand_candidates(command, canonical);
    entries.iter().find(|entry| {
        candidates
            .iter()
            .any(|candidate| entry_matches(entry, candidate))
    })
}

pub fn decide(
    command: &str,
    canonical: Option<&str>,
    entries: &[WhitelistEntry],
    mode: OperatingMode,
    session_granted: bool,
    key_auth_only: bool,
) -> PolicyDecision {
    if key_auth_only {
        return PolicyDecision {
            inject: false,
            rule: "ssh".into(),
            result: "cle-suffisante",
        };
    }

    match matching_entry(command, canonical, entries) {
        Some(entry) => {
            if mode == OperatingMode::Silent || session_granted {
                PolicyDecision {
                    inject: true,
                    rule: entry.command.clone(),
                    result: "autorise",
                }
            } else {
                PolicyDecision {
                    inject: false,
                    rule: entry.command.clone(),
                    result: "confirmation-requise",
                }
            }
        }
        None => PolicyDecision {
            inject: false,
            rule: "aucune".into(),
            result: "refus",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(command: &str, mode: MatchMode) -> WhitelistEntry {
        WhitelistEntry {
            command: command.into(),
            keyring_key: "k".into(),
            match_mode: mode,
            expires_at: None,
        }
    }

    #[test]
    fn refuse_sans_whitelist_meme_avec_grant() {
        let decision = decide(
            "sudo pacman -Syu",
            None,
            &[],
            OperatingMode::Standard,
            true,
            false,
        );
        assert!(!decision.inject);
        assert_eq!(decision.result, "refus");
    }

    #[test]
    fn prefix_n_englobe_pas_un_binaire_voisin() {
        let entries = vec![entry("ssh", MatchMode::Prefix)];
        assert!(matching_entry("ssh user@h", None, &entries).is_some());
        assert!(matching_entry("ssh-keygen", None, &entries).is_none());
    }

    #[test]
    fn sudo_command_absolu_matche_une_entree_sudo() {
        let entries = vec![entry("sudo pacman", MatchMode::Prefix)];
        assert!(matching_entry("/usr/bin/pacman -Syu", None, &entries).is_some());
    }

    #[test]
    fn entree_expiree_est_ignoree() {
        let mut expired = entry("sudo true", MatchMode::Exact);
        expired.expires_at = Some(1);
        assert!(matching_entry("sudo true", None, &[expired]).is_none());
    }

    #[test]
    fn mode_standard_exige_une_confirmation() {
        let entries = vec![entry("sudo true", MatchMode::Exact)];
        let decision = decide(
            "sudo true",
            None,
            &entries,
            OperatingMode::Standard,
            false,
            false,
        );
        assert!(!decision.inject);
        assert_eq!(decision.result, "confirmation-requise");
    }

    #[test]
    fn silent_injecte_si_whitelist() {
        let entries = vec![entry("sudo true", MatchMode::Exact)];
        let decision = decide(
            "sudo true",
            None,
            &entries,
            OperatingMode::Silent,
            false,
            false,
        );
        assert!(decision.inject);
        assert_eq!(decision.result, "autorise");
    }

    #[test]
    fn cle_ssh_suffisante_n_injecte_pas() {
        let entries = vec![entry("ssh user@prod", MatchMode::Prefix)];
        let decision = decide(
            "ssh alias",
            Some("ssh user@prod"),
            &entries,
            OperatingMode::Silent,
            true,
            true,
        );
        assert!(!decision.inject);
        assert_eq!(decision.result, "cle-suffisante");
    }

    #[test]
    fn details_audit_sans_secret() {
        let details = decision_details("mysql -pSuperSecret", "autorise");
        assert!(!details.contains("SuperSecret"));
        assert!(details.contains("resultat=autorise"));
    }
}
