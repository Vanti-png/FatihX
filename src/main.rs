// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod board;
mod edit;
mod geometry;
mod gfx;
#[cfg(all(windows, feature = "gif"))]
mod gif;
mod instruments;
mod media;
mod panels;
mod pdf;
mod platform;
mod render;
mod search;
mod sites;
mod state;
#[cfg(test)]
mod tests;
mod ui;
mod update;

fn main() {
    #[cfg(all(windows, feature = "gif"))]
    if std::env::args().nth(1).as_deref() == Some("--gif") { return gif::main(std::env::args().skip(2)); }
    platform::run();
}
