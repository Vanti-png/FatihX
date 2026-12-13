// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux'ta GIF penceresi ayrı programdır: WebKitGTK kurulu olmayan bilgisayarda asıl program yine açılır.
#[path = "../gif.rs"]
mod gif;
#[allow(dead_code)]
#[path = "../sites.rs"]
mod sites;

fn main() { gif::main(std::env::args().skip(1)); }
