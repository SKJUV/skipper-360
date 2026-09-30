mod commands;
mod ipc;

use anyhow::Result;
use clap::{CommandFactory, Parser, Subcommand};
use ipc::IpcClient;
use owo_colors::OwoColorize;
use skipper_core::Request;

#[derive(Parser)]
#[command(
    name = "skipper",
    version,
    about = "Skipper 360 - Password Keeper & Terminal Supervisor Daemon",
    long_about = "Skipper 360 monitors terminal PTYs, detects password prompts in real-time, and injects secure OS Keyring credentials."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialiser Skipper avec vos identifiants par défaut
    Init,
    /// Activer la surveillance des prompts
    Activate,
    /// Désactiver la surveillance
    Deactivate,
    /// Afficher l'état actuel du système
    Status,
    /// Configurer le mode opérationnel (standard ou silent)
    Mode {
        #[arg(value_name = "MODE")]
        mode: String,
    },
    /// Gérer la liste blanche de commandes
    #[command(alias = "w")]
    Whitelist {
        #[command(subcommand)]
        action: Option<WhitelistAction>,
    },
    /// Exécuter une commande sous la surveillance de Skipper
    Run {
        /// La commande à exécuter
        #[arg(trailing_var_arg = true)]
        command: Vec<String>,
    },
    /// Afficher le journal d'audit de sécurité
    Audit,
    /// Générer les scripts d'auto-complétion pour votre shell (bash, zsh, fish)
    Completion {
        /// Nom du shell (bash, zsh, fish)
        #[arg(value_name = "SHELL")]
        shell: String,
    },
    /// Diagnostic de santé de l'installation système
    Doctor,
    /// Autoriser l'injection dans ce terminal jusqu'à expiration
    Grant,
    /// Durée de la confirmation de session, en secondes (0 = 900)
    Timeout {
        /// Durée de validité de la confirmation (0 rétablit 900 secondes)
        #[arg(value_name = "SECONDS")]
        seconds: u32,
    },
    /// Réinitialiser toute la configuration et le trousseau
    Reset,
    /// Vérifier si une commande match la whitelist (renvoie code 0 si oui, 1 si non)
    #[command(hide = true)]
    CheckWhitelist {
        #[arg(trailing_var_arg = true)]
        command: Vec<String>,
    },
}

#[derive(Subcommand)]
enum WhitelistAction {
    /// Ajouter une commande à la whitelist
    Add {
        /// Mode de correspondance ("prefix" ou "exact")
        #[arg(short, long, value_name = "MODE")]
        mode: Option<String>,
        /// Durée de vie temporaire (ex: 30s, 10m, 1h, 2d)
        #[arg(short, long, value_name = "DURATION")]
        ttl: Option<String>,
        /// La commande à surveiller
        #[arg(trailing_var_arg = true)]
        command: Vec<String>,
    },
    /// Supprimer une commande de la whitelist
    Delete {
        /// La commande à supprimer
        #[arg(trailing_var_arg = true)]
        command: Vec<String>,
    },
    /// Lister les commandes de la whitelist
    List {
        /// Afficher les mots de passe en clair (nécessite sudo)
        #[arg(short, long)]
        show: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Init => commands::init::run().await?,
        Commands::Status => commands::status::run().await?,
        Commands::Doctor => {
            commands::doctor::run()?;
        }
        Commands::Grant => commands::grant::run()?,
        Commands::Audit => commands::audit::run()?,
        Commands::Completion { shell } => {
            let mut cmd = Cli::command();
            commands::completion::generate_completion(&shell, &mut cmd)?;
        }
        Commands::Activate => {
            let client = IpcClient::new()?;
            if let Err(e) = client.ensure_daemon_running().await {
                eprintln!(
                    "[ERR] {}",
                    format!("Échec au démarrage du daemon : {}", e).red()
                );
                return Ok(());
            }

            let req = Request::new("activate", serde_json::json!({}));
            match client.send_request(req).await {
                Ok(resp) => println!("[OK] {}", resp.message.bold().green()),
                Err(e) => eprintln!("[ERR] {}", format!("Échec d'activation : {}", e).red()),
            }
        }
        Commands::Deactivate => {
            let client = IpcClient::new()?;
            let req = Request::new("deactivate", serde_json::json!({}));
            match client.send_request(req).await {
                Ok(resp) => println!("[INFO] {}", resp.message.bold().yellow()),
                Err(e) => eprintln!("[ERR] {}", format!("Échec de désactivation : {}", e).red()),
            }
        }
        Commands::Mode { mode } => {
            let client = IpcClient::new()?;
            let req = Request::new("set_mode", serde_json::json!({ "mode": mode }));
            match client.send_request(req).await {
                Ok(resp) => println!("[INFO] {}", resp.message.bold().cyan()),
                Err(e) => eprintln!(
                    "[ERR] {}",
                    format!("Échec de changement de mode : {}", e).red()
                ),
            }
        }
        Commands::Whitelist { action } => match action {
            Some(WhitelistAction::Add { command, mode, ttl }) => {
                commands::whitelist::add(&command, mode, ttl).await?;
            }
            Some(WhitelistAction::Delete { command }) => {
                commands::whitelist::delete(&command).await?;
            }
            Some(WhitelistAction::List { show }) => {
                commands::whitelist::list(show)?;
            }
            None => {
                commands::whitelist::list(false)?;
            }
        },
        Commands::Run { command } => {
            let tty = commands::grant::ensure_for_run()?;
            commands::run::run(&command, tty.as_deref()).await?;
        }
        Commands::Timeout { seconds } => {
            commands::timeout::run(seconds).await?;
        }
        Commands::Reset => {
            if let Ok(manager) = skipper_core::ConfigManager::new() {
                let _ = std::fs::remove_file(manager.config_path());
            }
            let _ = skipper_core::KeyringManager::delete_default_password();
            ipc::notify_daemon_reload().await;
            println!(
                "[WARN] {}",
                "Réinitialisation de la configuration effectuée.".yellow()
            );
        }
        Commands::CheckWhitelist { command } => match commands::check_whitelist::check(&command) {
            Ok(true) => std::process::exit(0),
            _ => std::process::exit(1),
        },
    }

    Ok(())
}
