use super::*;
use std::net::TcpListener;
use std::time::Instant;

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct Fixture {
    dir: PathBuf,
    services: Vec<Arc<Service>>,
    port: u16,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("crater-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        create_dir_all(&dir).unwrap();
        let port = free_port();
        let broken = free_port();
        let config = dir.join("services.toml");
        std::fs::write(
            &config,
            format!(
                r#"
[web]
name = "Web teste"
description = "d"
url = "http://localhost:{port}"
ports = [{port}]
pre = ["echo preparando"]
start = "exec python3 -m http.server {port} --bind 127.0.0.1"
stop = ["echo parou"]

[broken]
name = "Quebrado"
ports = [{broken}]
pre = ["exit 3"]

[portless]
start = "exec sleep 30"
"#
            ),
        )
        .unwrap();
        let services = load(&config, &dir, &dir.join("logs")).unwrap();
        Self {
            dir,
            services,
            port,
        }
    }

    fn svc(&self, id: &str) -> &Arc<Service> {
        self.services.iter().find(|s| s.id() == id).unwrap()
    }

    fn wait_state(&self, id: &str, want: State) {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if self.svc(id).status().state == want {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        panic!(
            "{id} did not reach {want:?}, is {:?}",
            self.svc(id).status().state
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.services.iter().for_each(|s| s.kill_managed());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn loads_in_file_order_with_names() {
    let f = Fixture::new("order");
    let names: Vec<_> = f.services.iter().map(|s| s.status().name).collect();
    assert_eq!(names, ["Web teste", "Quebrado", "portless"]);
    assert_eq!(f.svc("web").status().state, State::Stopped);
}

#[test]
fn start_runs_pre_then_process_and_reports_running() {
    let f = Fixture::new("start");
    f.svc("web").start();
    f.wait_state("web", State::Running);
    assert!(f.svc("web").status().managed);
    let log = f.svc("web").log_tail(50);
    assert!(
        log.contains("$ echo preparando") && log.contains("preparando"),
        "{log}"
    );
    assert!(port_open(f.port));
}

#[test]
fn stop_kills_process_and_runs_stop_commands() {
    let f = Fixture::new("stop");
    f.svc("web").start();
    f.wait_state("web", State::Running);
    f.svc("web").stop();
    f.wait_state("web", State::Stopped);
    assert!(f.svc("web").log_tail(50).contains("parou"));
}

#[test]
fn portless_system_is_running_while_its_process_lives() {
    let f = Fixture::new("portless");
    assert_eq!(f.svc("portless").status().state, State::Stopped);
    f.svc("portless").start();
    f.wait_state("portless", State::Running);
    f.svc("portless").stop();
    f.wait_state("portless", State::Stopped);
}

#[test]
fn failing_pre_sets_error_and_stays_stopped() {
    let f = Fixture::new("broken");
    f.svc("broken").start();
    let end = Instant::now() + Duration::from_secs(10);
    while f.svc("broken").status().error.is_none() && Instant::now() < end {
        thread::sleep(Duration::from_millis(100));
    }
    let status = f.svc("broken").status();
    assert_eq!(status.error.as_deref(), Some("falhou: exit 3"));
    assert_eq!(status.state, State::Stopped);
}

#[test]
fn kill_managed_leaves_nothing_listening() {
    let f = Fixture::new("kill");
    f.svc("web").start();
    f.wait_state("web", State::Running);
    f.svc("web").kill_managed();
    f.wait_state("web", State::Stopped);
}

#[test]
fn project_tag_and_log_name_are_scoped() {
    let f = Fixture::new("proj");
    let config = f.dir.join("services.toml");
    let tagged = load_project("acme", &config, &f.dir, &f.dir.join("logs")).unwrap();
    assert_eq!(tagged[0].project(), "acme");
    assert_eq!(tagged[0].status().project, "acme");
    assert!(tagged[0].log_file.ends_with("acme-web.log"));
    assert!(f.svc("web").log_file.ends_with("web.log"));
}

#[test]
fn check_command_decides_running_without_ports_or_process() {
    let dir = std::env::temp_dir().join(format!("crater-test-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    create_dir_all(&dir).unwrap();
    let flag = dir.join("up");
    let config = dir.join("services.toml");
    // `pre`/`stop` stand in for the remote "up -d"/"stop"; `check` reads the fake remote state
    std::fs::write(
        &config,
        format!(
            "[remote]\ncheck = \"test -f {0}\"\npre = [\"touch {0}\"]\nstop = [\"rm -f {0}\"]\n",
            flag.display()
        ),
    )
    .unwrap();
    let svc = load(&config, &dir, &dir.join("logs")).unwrap().remove(0);
    let wait = |want: State| {
        let end = Instant::now() + Duration::from_secs(10);
        while svc.status().state != want && Instant::now() < end {
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(svc.status().state, want);
    };
    wait(State::Stopped);
    // right after a start/stop the old answer is not trusted until `check` ran again
    let activity = |svc: &Service| svc.status().activity;
    svc.start();
    wait(State::Running);
    svc.stop();
    wait(State::Stopped);
    let end = Instant::now() + Duration::from_secs(10);
    while activity(&svc).is_some() && Instant::now() < end {
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(activity(&svc), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn activity_shows_verifying_until_first_check_and_starting_while_busy() {
    let f = Fixture::new("activity");
    // no `check` configured: nothing to verify
    assert_eq!(f.svc("web").status().activity, None);
    let dir = f.dir.join("act");
    create_dir_all(&dir).unwrap();
    let config = dir.join("services.toml");
    std::fs::write(
        &config,
        "[r]\ncheck = \"sleep 0.3; true\"\npre = [\"sleep 0.5\"]\n",
    )
    .unwrap();
    let svc = load(&config, &dir, &dir.join("logs")).unwrap().remove(0);
    svc.status(); // first look kicks the background check
    assert_eq!(svc.status().activity, Some("verificando…"));
    let end = Instant::now() + Duration::from_secs(10);
    while svc.status().activity.is_some() && Instant::now() < end {
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(svc.status().state, State::Running);
    svc.start();
    assert_eq!(svc.status().activity, Some("iniciando…"));
}

#[test]
fn check_exit_255_is_unreachable_and_other_failures_are_stopped() {
    let dir = std::env::temp_dir().join(format!("crater-test-unreach-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    create_dir_all(&dir).unwrap();
    let config = dir.join("services.toml");
    std::fs::write(
        &config,
        "[off]\ncheck = \"exit 255\"\n[down]\ncheck = \"exit 1\"\n",
    )
    .unwrap();
    let svcs = load(&config, &dir, &dir.join("logs")).unwrap();
    let wait = |svc: &Service, want: State| {
        let end = Instant::now() + Duration::from_secs(10);
        while svc.status().activity.is_some() && Instant::now() < end {
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(svc.status().state, want);
    };
    // file order: `off`, then `down`
    wait(&svcs[0], State::Unreachable);
    wait(&svcs[1], State::Stopped);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_on_another_host_is_unreachable_and_never_runs_anything() {
    let dir = std::env::temp_dir().join(format!("crater-test-onlyon-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    create_dir_all(&dir).unwrap();
    let marker = dir.join("ran");
    let config = dir.join("services.toml");
    let host = super::hostname();
    std::fs::write(
        &config,
        format!(
            "[far]\nonly_on = \"no-such-host\"\nstart = \"touch {0}\"\n[here]\nonly_on = \"{host}\"\nstart = \"sleep 5\"\n",
            marker.display()
        ),
    )
    .unwrap();
    let svcs = load(&config, &dir, &dir.join("logs")).unwrap();
    assert_eq!(svcs[0].status().state, State::Unreachable);
    svcs[0].start();
    svcs[0].stop();
    thread::sleep(Duration::from_millis(300));
    assert!(!marker.exists());
    // the named host itself behaves as before (stopped: no ports, nothing started)
    assert_eq!(svcs[1].status().state, State::Stopped);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pending_status_is_instant_even_with_ports_that_never_answer() {
    let f = Fixture::new("pending");
    let start = Instant::now();
    let pending = f.svc("web").pending_status();
    assert!(
        start.elapsed() < Duration::from_millis(50),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(
        (pending.id.as_str(), pending.state, pending.activity),
        ("web", State::Stopped, Some("verificando…"))
    );
    assert!(!pending.managed && pending.error.is_none());
}

#[test]
fn db_is_the_optional_pgcli_alias_of_a_system() {
    let dir = std::env::temp_dir().join(format!("crater-test-db-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    create_dir_all(&dir).unwrap();
    let config = dir.join("services.toml");
    std::fs::write(
        &config,
        "[back]\ndb = \"acme\"\n\n[front]\nname = \"Front\"\n",
    )
    .unwrap();
    let services = load(&config, &dir, &dir.join("logs")).unwrap();
    assert_eq!(services[0].db(), Some("acme"));
    assert_eq!(services[1].db(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn read_only_never_starts_or_stops() {
    let dir = std::env::temp_dir().join(format!("crater-test-readonly-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    create_dir_all(&dir).unwrap();
    let marker = dir.join("ran");
    let config = dir.join("services.toml");
    std::fs::write(
        &config,
        format!(
            "[watch]\nread_only = true\ncheck = \"true\"\npre = [\"touch {0}\"]\nstop = [\"touch {0}\"]\n",
            marker.display()
        ),
    )
    .unwrap();
    let svcs = load(&config, &dir, &dir.join("logs")).unwrap();
    assert!(svcs[0].read_only());
    svcs[0].start();
    svcs[0].stop();
    svcs[0].stop_in_background();
    thread::sleep(Duration::from_millis(300));
    assert!(!marker.exists());
}

#[test]
fn another_hub_sees_and_stops_what_this_one_started() {
    let dir = std::env::temp_dir().join(format!("hub-pid-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let registry = dir.join("services.toml");
    std::fs::write(&registry, "[w]\nstart = \"exec sleep 30\"\n").unwrap();
    let first = load(&registry, &dir, &dir).unwrap().remove(0);
    let second = load(&registry, &dir, &dir).unwrap().remove(0);
    first.start();
    let wait = |want: State| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while second.status().state != want {
            assert!(Instant::now() < deadline, "never reached {want:?}");
            // the starter reaps its child, as a hub does on every status
            first.status();
            thread::sleep(Duration::from_millis(20));
        }
    };
    wait(State::Running);
    assert!(second.can_stop());
    second.stop();
    wait(State::Stopped);
    assert!(!second.can_stop());
    let _ = std::fs::remove_dir_all(&dir);
}
