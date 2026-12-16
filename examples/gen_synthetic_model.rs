// SPDX-FileCopyrightText: Teffen Ellis and Mailwoman contributors
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Commercial

//! Writes a tiny synthetic `MWN1` model + `model-card.json` fixture to a target directory for
//! integration testing.

use std::path::PathBuf;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            eprintln!("usage: gen_synthetic_model <output-dir>");
            std::process::exit(2);
        });

    pg_mailwoman::synthetic::write_synthetic_model_dir(&dir).unwrap_or_else(|err| {
        eprintln!(
            "failed to write synthetic model to {}: {err}",
            dir.display()
        );
        std::process::exit(1);
    });

    println!(
        "wrote synthetic model ({}) to {}",
        pg_mailwoman::synthetic::SYNTHETIC_MODEL_VERSION,
        dir.display()
    );
}
