//! `hub bots-login [ambiente]`: logs in as an admin and saves `admin_token` in the environment's config.
//! The password is read without echo and neither it nor the token is ever printed.

use anyhow::{Context, bail};
use bot_worker::config;
use bot_worker::http::{Curl, Transport};
use bot_worker::login;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// Terminal state saved with `stty -g`; restored on drop, so also on errors and on Ctrl-C (handled as a key).
struct Raw(String);

impl Raw {
    /// No echo, byte-at-a-time and Ctrl-C delivered as a byte (so we can always restore).
    fn enter() -> anyhow::Result<Raw> {
        let saved = Command::new("stty")
            .arg("-g")
            .stdin(Stdio::inherit())
            .output()
            .context("rodando stty")?;
        if !saved.status.success() {
            bail!("a senha precisa ser digitada num terminal interativo");
        }
        let saved = String::from_utf8_lossy(&saved.stdout).trim().to_string();
        let ok = Command::new("stty")
            .args(["-echo", "-icanon", "-isig", "min", "1"])
            .stdin(Stdio::inherit())
            .status()
            .is_ok_and(|s| s.success());
        let raw = Raw(saved);
        if !ok {
            bail!("não consegui desligar o eco do terminal");
        }
        Ok(raw)
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = Command::new("stty")
            .arg(&self.0)
            .stdin(Stdio::inherit())
            .status();
    }
}

/// Edits a password typed byte by byte: Enter ends, Backspace erases, Ctrl-C/Ctrl-D abort.
fn read_secret(input: &mut impl Read) -> anyhow::Result<String> {
    let mut buf: Vec<u8> = Vec::new();
    let mut b = [0u8; 1];
    loop {
        if input.read(&mut b)? == 0 {
            bail!("entrada encerrada");
        }
        match b[0] {
            b'\n' | b'\r' => break,
            3 => bail!("cancelado"),
            4 if buf.is_empty() => bail!("cancelado"),
            8 | 127 => {
                // drop one whole UTF-8 character
                while buf.pop().is_some_and(|c| c & 0xC0 == 0x80) {}
            }
            c => buf.push(c),
        }
    }
    String::from_utf8(buf).context("senha não é UTF-8 válido")
}

fn prompt_password() -> anyhow::Result<String> {
    print!("Senha: ");
    std::io::stdout().flush()?;
    let secret = {
        let _guard = Raw::enter()?;
        read_secret(&mut std::io::stdin().lock())
    };
    println!();
    secret
}

fn prompt_email() -> anyhow::Result<String> {
    print!("E-mail: ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line)? == 0 {
        bail!("entrada encerrada");
    }
    Ok(line.trim().to_string())
}

/// Config file of the environment `name` (default "prod"); clear error when it does not exist.
pub fn env_file(dir: &Path, name: Option<&str>) -> anyhow::Result<std::path::PathBuf> {
    let name = name.unwrap_or("prod");
    let path = config::env_path(dir, name);
    if !path.exists() {
        bail!(
            "ambiente \"{name}\" não encontrado: {} não existe (crie o arquivo com `base_url = \"https://...\"`)",
            path.display()
        );
    }
    Ok(path)
}

/// Logs in through `anon`/`authed` and saves the token into `path`. Returns the success message.
pub fn login_and_save(
    path: &Path,
    anon: &dyn Transport,
    authed: &dyn Fn(&str) -> Box<dyn Transport>,
    email: &str,
    password: &str,
) -> anyhow::Result<String> {
    if email.is_empty() || password.is_empty() {
        bail!("e-mail e senha são obrigatórios");
    }
    let token = login::login(anon, authed, email, password)?;
    config::set_admin_token(path, &token)?;
    Ok(format!("Login ok, token salvo em {}", path.display()))
}

pub fn run(env: Option<&str>) -> anyhow::Result<()> {
    let path = env_file(&config::config_dir(), env)?;
    let cfg = config::load(&path)?;
    println!(
        "Ambiente: {} · {}",
        config::env_name(&path),
        config::host_of(&cfg.base_url)
    );
    let email = prompt_email()?;
    let password = prompt_password()?;
    let base = cfg.base_url.clone();
    let anon = Curl {
        base_url: cfg.base_url,
        token: String::new(),
    };
    let authed = move |t: &str| -> Box<dyn Transport> {
        Box::new(Curl {
            base_url: base.clone(),
            token: t.to_string(),
        })
    };
    println!(
        "{}",
        login_and_save(&path, &anon, &authed, &email, &password)?
    );
    Ok(())
}

#[cfg(test)]
mod tests;
