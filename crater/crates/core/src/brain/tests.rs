use super::*;
use std::sync::Mutex;

static RAN: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

fn fake(s: &Shortcut, texto: &str) -> anyhow::Result<()> {
    RAN.lock().unwrap().push((s.id.clone(), texto.into()));
    Ok(())
}

fn brain(tag: &str, file: Option<&str>) -> Brain {
    let home = std::env::temp_dir().join(format!("regolith-brain-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let mut b = Brain::new(home);
    b.runner = fake;
    if let Some(text) = file {
        b.shortcuts = parse(text).unwrap();
    }
    b
}

#[test]
fn default_file_is_valid_and_matches_what_is_said() {
    let list = parse(DEFAULT).unwrap();
    let said = |h: &str| matching(&list, h).map(|(i, t)| (list[i].id.as_str(), t));
    assert_eq!(said("Abrir o Chrome."), Some(("chrome", String::new())));
    assert_eq!(
        said("Mega Brain, mandar email reunião de sexta."),
        Some(("email", "reunião de sexta".into()))
    );
    assert_eq!(said("Record on note"), Some(("anotar", String::new())));
    assert_eq!(
        said("pesquisar receita de bolo"),
        Some(("pesquisar", "receita de bolo".into()))
    );
    // no meio da frase não vale: conversa não dispara atalho
    assert_eq!(said("eu quero abrir o chrome depois"), None);
}

#[test]
fn broken_entries_are_refused() {
    assert!(parse("[a]\ntipo = \"voar\"").is_err());
    assert!(parse("[a]\ntipo = \"link\"").is_err());
    assert!(parse("[a]\ntipo = \"link\"\nalvo = \"file:///etc/passwd\"").is_err());
    // comando confirma mesmo que o arquivo diga que não
    let c = parse("[a]\ntipo = \"comando\"\nalvo = \"ls\"\nconfirmar = false").unwrap();
    assert!(c[0].confirmar);
}

#[test]
fn commands_wait_for_a_yes() {
    let mut b = brain(
        "confirma",
        Some("[limpar]\nfalar = [\"limpar\"]\ntipo = \"comando\"\nalvo = \"true\""),
    );
    b.hear("limpar tudo");
    assert_eq!(b.snapshot().pending.unwrap().texto, "tudo");
    b.hear("Não.");
    assert!(b.snapshot().pending.is_none());
    assert!(!RAN.lock().unwrap().iter().any(|r| r.0 == "limpar"));
    b.hear("limpar");
    b.hear("confirma");
    assert!(RAN.lock().unwrap().iter().any(|r| r.0 == "limpar"));
}

#[test]
fn a_note_takes_every_phrase_until_the_finish_word() {
    let mut b = brain("nota", None);
    let file = b.home.join("n.txt");
    std::fs::write(&file, "").unwrap();
    b.note = Some(Note {
        path: file.to_string_lossy().into_owned(),
        lines: Vec::new(),
    });
    b.hear("abrir o chrome");
    assert_eq!(
        ending("leite e pão. Finish.", "finish").as_deref(),
        Some("leite e pão")
    );
    b.write_note("leite e pão");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "abrir o chrome\nleite e pão\n"
    );
}

#[test]
fn something_unknown_is_only_reported() {
    let mut b = brain("nada", None);
    b.hear("bom dia");
    assert_eq!(b.snapshot().log[0].text, "não entendi: bom dia");
    assert!(!b.log[0].ok);
}

#[test]
fn the_listener_wrapper_dies_with_its_input_and_keeps_the_exit_code() {
    let run = |args: &[&str]| {
        Command::new("bash")
            .args(["-c", WATCH, "ouvido"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap()
    };
    // `wait` do std fecha a entrada antes de esperar: por isso o laço com `try_wait`
    let status = |c: &mut Child| {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(s) = c.try_wait().unwrap() {
                return s;
            }
            assert!(Instant::now() < until, "o ouvido não terminou");
            thread::sleep(Duration::from_millis(20));
        }
    };
    assert_eq!(status(&mut run(&["sh", "-c", "exit 75"])).code(), Some(75));
    let mut long = run(&["sleep", "60"]);
    drop(long.stdin.take());
    assert!(!status(&mut long).success());
}
