/// Faits tirés de `ssh -G` : destination canonique et besoin d'un mot de passe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshFacts {
    pub canonical: String,
    pub key_auth_only: bool,
}

const SSH_FLAGS_WITH_ARG: &[&str] = &[
    "-b", "-c", "-D", "-E", "-e", "-F", "-I", "-i", "-J", "-L", "-l", "-m", "-O", "-o", "-p", "-Q",
    "-R", "-S", "-W", "-w",
];

/// Dernier argument positionnel d'une ligne `ssh`, qui porte la destination.
pub fn destination_token(command: &str) -> Option<String> {
    let mut parts = command.split_whitespace();
    let argv0 = parts.next()?;
    let base = argv0.rsplit('/').next().unwrap_or(argv0);
    if base != "ssh" {
        return None;
    }

    let tokens: Vec<&str> = parts.collect();
    let mut index = 0;
    let mut dest: Option<&str> = None;
    while index < tokens.len() {
        let token = tokens[index];
        if token == "--" {
            dest = tokens.get(index + 1).copied();
            break;
        }
        if let Some(flag) = SSH_FLAGS_WITH_ARG
            .iter()
            .find(|flag| token.starts_with(*flag))
        {
            if token == *flag {
                index += 2;
                continue;
            }
            if token.len() > flag.len() && !token[flag.len()..].starts_with('-') && flag.len() == 2
            {
                index += 1;
                continue;
            }
        }
        if token.starts_with('-') {
            index += 1;
            continue;
        }
        dest = Some(token);
        index += 1;
    }
    dest.map(str::to_string)
}

/// Interprète la sortie de `ssh -G <dest>`.
pub fn facts_from_g_output(dest_fallback: &str, output: &str) -> SshFacts {
    let mut user = String::new();
    let mut hostname = String::new();
    let mut password_auth = true;
    let mut kbd_interactive = true;

    for line in output.lines() {
        let mut cols = line.split_whitespace();
        let key = cols.next().unwrap_or("");
        let value = cols.next().unwrap_or("");
        match key {
            "user" if !value.is_empty() => user = value.to_string(),
            "hostname" if !value.is_empty() => hostname = value.to_string(),
            "passwordauthentication" => password_auth = value != "no",
            "kbdinteractiveauthentication" => kbd_interactive = value != "no",
            _ => {}
        }
    }

    if hostname.is_empty() {
        hostname = dest_fallback
            .rsplit('@')
            .next()
            .unwrap_or(dest_fallback)
            .to_string();
    }
    if user.is_empty() {
        if let Some((parsed_user, _)) = dest_fallback.split_once('@') {
            user = parsed_user.to_string();
        }
    }

    let canonical = if user.is_empty() {
        format!("ssh {hostname}")
    } else {
        format!("ssh {user}@{hostname}")
    };

    SshFacts {
        canonical,
        key_auth_only: !password_auth && !kbd_interactive,
    }
}

/// Interroge `ssh -G` pour la destination de `command`. Aucune connexion réseau.
pub fn query_ssh(command: &str) -> Option<SshFacts> {
    let dest = destination_token(command)?;
    let output = std::process::Command::new("ssh")
        .args(["-G", "--", &dest])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Some(facts_from_g_output(&dest, &text))
}

/// Reconstitue `ssh user@host` depuis le prompt affiché à ASKPASS.
pub fn command_from_askpass_prompt(prompt: &str) -> Option<String> {
    let marker = "'s password";
    let before = prompt.split(marker).next()?;
    let token = before.split_whitespace().last()?.trim_matches(['\'', '"']);
    if token.contains('@') {
        return Some(format!("ssh {token}"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_ignore_le_port() {
        assert_eq!(
            destination_token("ssh -p 22 user@alias"),
            Some("user@alias".into())
        );
    }

    #[test]
    fn ssh_g_hote_par_cle() {
        let output = "user ada\nhostname prod.example\npasswordauthentication no\nkbdinteractiveauthentication no\n";
        let facts = facts_from_g_output("alias-prod", output);
        assert_eq!(facts.canonical, "ssh ada@prod.example");
        assert!(facts.key_auth_only);
    }

    #[test]
    fn ssh_g_mot_de_passe_encore_possible() {
        let output = "user ada\nhostname prod.example\npasswordauthentication yes\nkbdinteractiveauthentication no\n";
        let facts = facts_from_g_output("alias-prod", output);
        assert!(!facts.key_auth_only);
    }

    #[test]
    fn prompt_askpass_ssh() {
        assert_eq!(
            command_from_askpass_prompt("ada@prod.example's password: "),
            Some("ssh ada@prod.example".into())
        );
    }
}
