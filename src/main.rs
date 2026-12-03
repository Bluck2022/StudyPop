#![cfg_attr(windows, windows_subsystem = "windows")]

mod config;
mod grammar;
mod remote_mgr;
mod translator;
mod vocab;

#[cfg(windows)]
mod control_server;
#[cfg(windows)]
mod review_popup;
#[cfg(windows)]
mod win_main;
#[cfg(windows)]
mod win_spell;
#[cfg(windows)]
mod win_util;

#[cfg(windows)]
pub(crate) use win_main::{app, launch_study_app, post_ui, UiEvent};

#[cfg(target_os = "macos")]
mod macos_app;
#[cfg(target_os = "macos")]
mod macos_native;
#[cfg(target_os = "macos")]
mod macos_spell;

fn main() {
    #[cfg(windows)]
    win_main::run();
    #[cfg(target_os = "macos")]
    macos_app::run();
}
