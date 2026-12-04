// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! A development binary, built only with the `extra-bin` feature (spec 0529).

fn main() {
    println!("{} extra", consumer_fixture_app::NAME);
}
