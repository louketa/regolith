//! `theme` — one theme system for WezTerm, tmux, nvim, zsh and the rest. Same CLI as the Python original.

use std::path::PathBuf;
use theme_engine::ctx::{CLASSIC, Ctx};
use theme_engine::install::{
    activate, apply_claude, build, export_nvim, next_theme, preview, preview_live, preview_wezterm,
    sync_wezterm,
};
use theme_engine::palette::{label, load, palettes};
use theme_engine::reload::repair;
use theme_engine::state::{current, last_theme};

const HELP: &str = "theme — sistema de temas único para WezTerm, tmux, nvim, zsh e demais ferramentas.

Uso:
  theme list              lista as paletas
  theme current           mostra o tema ativo
  theme set <nome>        ativa um tema (gera tudo e recarrega o que der)
  theme toggle            alterna entre o último tema e o clássico (visual original)
  theme next | prev       cicla entre os temas (sem o clássico)
  theme build [nome]      só gera os arquivos (não muda o estado)
  theme preview <nome>    prévia leve (tmux + shells) sem mudar o estado; usada pelo seletor
                          (--wezterm recolore o WezTerm também, gravando o arquivo dele; --live recolore
                          só pelo aviso instantâneo, sem reload: prévia rápida da busca do tmux)
  theme repair            limpa estado acumulado do tmux e redesenha (se algo ficar estranho)
  theme sync              exporta os temas para o seletor do WezTerm (Ctrl+Alt+T)
  theme export nvim [n]   exporta o colorscheme do nvim como pacote independente

Um tema é um arquivo em palettes/<nome>.toml. Para criar outro: copie um existente e edite.";

fn run(args: &[String]) -> anyhow::Result<()> {
    let ctx = Ctx::from_env()?;
    let arg = |i: usize| args.get(i).map(String::as_str);
    let need = |i: usize, usage: &str| arg(i).ok_or_else(|| anyhow::anyhow!("uso: {usage}"));
    match arg(1).unwrap_or("current") {
        "-h" | "--help" | "help" => println!("{HELP}"),
        "list" => {
            let cur = current(&ctx);
            for n in palettes(&ctx) {
                println!(
                    "{}{n}  — {}",
                    if n == cur { "* " } else { "  " },
                    label(&load(&ctx, &n)?)
                );
            }
        }
        "current" => println!("{}", current(&ctx)),
        "set" => println!("{}", activate(&ctx, need(2, "theme set <nome>")?)?),
        "preview" => {
            let name = need(2, "theme preview <nome> [--wezterm|--live]")?;
            match arg(3) {
                Some("--wezterm") => preview_wezterm(&ctx, name)?,
                Some("--live") => preview_live(&ctx, name)?,
                _ => preview(&ctx, name)?,
            }
        }
        "toggle" => {
            let target = if current(&ctx) == CLASSIC {
                last_theme(&ctx)
            } else {
                CLASSIC.to_string()
            };
            println!("{}", activate(&ctx, &target)?);
        }
        cmd @ ("next" | "prev") => {
            println!("{}", activate(&ctx, &next_theme(&ctx, cmd == "next"))?)
        }
        "repair" => println!("{}", repair(&ctx)),
        // internal: applied in the background by `install_extras`
        "_claude" => apply_claude(
            &ctx,
            need(2, "theme _claude <nome> [atraso]")?,
            arg(3).and_then(|s| s.parse().ok()).unwrap_or(0.0),
        )?,
        // internal: wallpaper crossfade + polybar + Plank, spawned by `activate` (native Linux/X11 only)
        "_desktop" => theme_engine::desktop::run(
            &ctx,
            need(2, "theme _desktop <nome> [--now]")?,
            arg(3) == Some("--now"),
        )?,
        "sync" => {
            sync_wezterm(&ctx)?;
            println!(
                "exportado para o WezTerm: {}",
                ctx.wez_themes_dir().display()
            );
        }
        "build" => {
            let names: Vec<String> = if args.len() > 2 {
                args[2..].to_vec()
            } else {
                vec![current(&ctx)]
            };
            for n in names {
                build(&ctx, &n)?;
                println!("gerado: {n}");
            }
        }
        "export" => {
            let what = arg(2).unwrap_or("nvim");
            if what != "nvim" {
                anyhow::bail!(
                    "export '{what}' não suportado (use: theme export nvim [tema] [pasta])"
                );
            }
            let name = arg(3).map(String::from).unwrap_or_else(|| current(&ctx));
            let outdir = arg(4)
                .map(PathBuf::from)
                .unwrap_or_else(|| ctx.root.join("exports").join(format!("{name}.nvim")));
            println!("{}", export_nvim(&ctx, &name, &outdir)?);
        }
        other => anyhow::bail!("comando desconhecido '{other}'. Veja `theme help`."),
    }
    Ok(())
}

fn main() {
    // Rust ignores SIGPIPE by default, which turns `theme list | head` into a panic; behave like a normal CLI.
    // SAFETY: restoring the default disposition of SIGPIPE before doing anything else.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    theme_engine::ctx::trace("processo iniciado");
    let args: Vec<String> = std::env::args().collect();
    if let Err(e) = run(&args) {
        eprintln!("theme: {e:#}");
        std::process::exit(1);
    }
}
