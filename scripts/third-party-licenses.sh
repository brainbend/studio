#!/usr/bin/env bash
# Writes THIRD-PARTY-LICENSES.md: the license text and copyright notice of every dependency that ships in
# a download, then the notices of the icon font and spelling word list built into the app. Fails if a
# dependency uses a license that is not listed in about.toml.
# Needs: cargo install cargo-about --locked --features cli
set -euo pipefail
cd "$(dirname "$0")/.."
out=THIRD-PARTY-LICENSES.md
cargo about generate -m apps/brainbend-studio/Cargo.toml about.hbs -o "$out"

# Not Rust crates, so cargo-about does not see them: both are compiled into the app.
notice() {
    printf -- '---\n\n## %s\n\nBuilt into the app (%s).\n\n```\n' "$1" "$2" >> "$out"
    cat "$3" >> "$out"
    printf '```\n\n' >> "$out"
}
notice "Phosphor Icons (MIT License)" "assets/icons/Phosphor.ttf" assets/icons/LICENSE-Phosphor-MIT.txt
notice "Hunspell en_US dictionary from SCOWL" "crates/spell/dict/en_US.aff and en_US.dic" crates/spell/dict/LICENSE-en_US-SCOWL.txt
# Some license texts come with Windows line endings; drop them so the file is the same wherever it is made.
perl -pi -e 's/\r$//' "$out"
echo "Wrote $out"
