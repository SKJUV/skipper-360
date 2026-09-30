use secrecy::SecretString;
use skipper_core::{AlignedSecretBuffer, Config, KeyringManager, Result, SkipperError};

pub struct PasswordInjector;

impl PasswordInjector {
    pub fn resolve_password(
        command: &str,
        canonical: Option<&str>,
        config: &Config,
    ) -> Result<SecretString> {
        let entry = skipper_core::matching_entry(command, canonical, &config.whitelist.entries)
            .ok_or_else(|| {
                SkipperError::PermissionDenied(
                    "commande hors whitelist, mot de passe par défaut non utilisé".into(),
                )
            })?;
        tracing::info!(
            "Match Whitelist pour la commande '{}' via la règle '{}'",
            command,
            entry.command
        );
        KeyringManager::get_whitelist_password(&entry.keyring_key)
    }

    pub fn format_aligned_buffer(password: &SecretString) -> AlignedSecretBuffer {
        AlignedSecretBuffer::from_secret(password)
    }
}
