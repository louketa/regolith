//! `regolith-core`: a parte do regolith que não desenha. O TUI (`hub`) e a GUI (`regolith-api`) leem os mesmos
//! módulos; cada front-end só traduz o resultado para a sua tela.

pub mod agents_src;
pub mod bots_tab;
pub mod brain;
pub mod calc_src;
pub mod confedit;
pub mod daily_src;
pub mod groups;
pub mod home_cfg;
pub mod home_src;
pub mod inspect;
pub mod locations;
pub mod products;
pub mod prospect;
pub mod settings;
pub mod ssh_tab;
pub mod sync_state;
pub mod test_runs;
pub mod toasts;
pub mod voz_conf;
