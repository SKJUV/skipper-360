use secrecy::ExposeSecret;
use skipper_core::{
    command_from_askpass_prompt, current_tty, decide, decision_details, has_grant, matching_entry,
    query_ssh, AuditAction, AuditLogger, ConfigManager, KeyringManager,
};

fn observed_command() -> String {
    if let Ok(sudo_command) = std::env::var("SUDO_COMMAND") {
        if !sudo_command.trim().is_empty() {
            return sudo_command;
        }
    }
    let prompt = std::env::args().nth(1).unwrap_or_default();
    command_from_askpass_prompt(&prompt).unwrap_or_default()
}

fn main() {
    let command = observed_command();
    let config = match ConfigManager::new().and_then(|manager| manager.load()) {
        Ok(config) => config,
        Err(err) => {
            eprintln!("skipper-askpass: configuration illisible: {err}");
            std::process::exit(1);
        }
    };

    let facts = query_ssh(&command);
    let canonical = facts.as_ref().map(|item| item.canonical.clone());
    let granted = current_tty().is_some_and(|tty| has_grant(&tty));
    let decision = decide(
        &command,
        canonical.as_deref(),
        &config.whitelist.entries,
        config.general.mode,
        granted,
        facts.as_ref().is_some_and(|item| item.key_auth_only),
    );

    if let Ok(audit) = AuditLogger::new() {
        let _ = audit.log(
            AuditAction::InjectionDecided,
            &command,
            decision_details(&decision.rule, decision.result),
        );
    }

    if !decision.inject {
        eprintln!(
            "skipper-askpass: {}",
            decision_details(&decision.rule, decision.result)
        );
        std::process::exit(1);
    }

    let entry = match matching_entry(&command, canonical.as_deref(), &config.whitelist.entries) {
        Some(entry) => entry,
        None => {
            eprintln!("skipper-askpass: regle=aucune resultat=refus");
            std::process::exit(1);
        }
    };

    match KeyringManager::get_whitelist_password(&entry.keyring_key) {
        Ok(secret) => {
            println!("{}", secret.expose_secret());
        }
        Err(err) => {
            eprintln!("skipper-askpass: trousseau illisible: {err}");
            std::process::exit(1);
        }
    }
}
