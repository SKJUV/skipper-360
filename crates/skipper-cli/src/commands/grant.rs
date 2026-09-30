use anyhow::{anyhow, Result};
use dialoguer::Confirm;
use owo_colors::OwoColorize;
use skipper_core::{current_tty, grant_ttl_secs, has_grant, issue, ConfigManager, OperatingMode};

pub fn ensure_for_run() -> Result<Option<String>> {
    let tty = current_tty();
    let manager = ConfigManager::new()?;
    let config = manager.load()?;
    if config.general.mode == OperatingMode::Silent {
        return Ok(tty);
    }
    let Some(ref name) = tty else {
        eprintln!(
            "[INFO] {}",
            "Pas de terminal de contrôle : l'injection restera refusée.".yellow()
        );
        return Ok(None);
    };
    if has_grant(name) {
        return Ok(tty);
    }
    let accepted = Confirm::new()
        .with_prompt("Autoriser l'injection Skipper dans ce terminal jusqu'à expiration ?")
        .default(false)
        .interact()?;
    if accepted {
        issue(name, grant_ttl_secs(config.general.timeout_seconds))?;
        println!("[OK] {}", "Confirmation de session enregistrée.".green());
    }
    Ok(tty)
}

pub fn run() -> Result<()> {
    let Some(tty) = current_tty() else {
        return Err(anyhow!(
            "Pas de terminal de contrôle (/dev/tty). Lancez skipper grant depuis un terminal."
        ));
    };
    let manager = ConfigManager::new()?;
    let config = manager.load()?;
    let accepted = Confirm::new()
        .with_prompt(format!(
            "Autoriser l'injection dans {} pendant {} s ?",
            tty,
            grant_ttl_secs(config.general.timeout_seconds)
        ))
        .default(false)
        .interact()?;
    if !accepted {
        println!("[INFO] {}", "Confirmation refusée.".yellow());
        return Ok(());
    }
    issue(&tty, grant_ttl_secs(config.general.timeout_seconds))?;
    println!("[OK] {}", "Confirmation de session enregistrée.".green());
    Ok(())
}
