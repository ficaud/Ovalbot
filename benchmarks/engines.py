"""Compile both revisions into one temporary release binary without modifying the checkout."""
import gzip
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BASE = "2e92e9aecc7f755d8593d7311cf8f06d12e7022c"
CLUB = "bot/parser/src/app/clubs/larochelle"
RULES = "src/services/bot/purchases.rs"


def section(text, start, end):
    """Fail on missing boundaries rather than running an incomplete benchmark."""
    pos = text.index(start)
    return text[pos:text.index(end, pos)]


def source(path, baseline):
    """Read the pinned Git object or current source."""
    if baseline:
        return subprocess.check_output(["git", "show", f"{BASE}:{path}"], text=True)
    return Path(path).read_text()


def prepare(out):
    """Extract the private planning functions and the production HTML readers."""
    shutil.copy("Cargo.lock", out)
    shutil.copy("benchmarks/engines.rs", out / "main.rs")
    for name in ("seat_page", "seat_page_resale_open", "page_out_of_stock"):
        compressed = Path(CLUB, "fixtures", name + ".html.gz").read_bytes()
        (out / name).write_bytes(gzip.decompress(compressed))
    for name in ("baseline", "optimized"):
        rules = source(RULES, name == "baseline")
        planners = section(rules, "// ============================== PLANNERS", "// ============================== CLAIMS")
        helpers = section(rules, "const PELOUSE_PRICE_CENTS:", "// ============================== TESTS")
        (out / f"{name}.rs").write_text(planners + helpers)
        page = source(f"{CLUB}/parse_seat.rs", name == "baseline")
        page = section(page, "use crate::{", "#[cfg(test)]").replace("use crate::{", "use parser::{")
        (out / f"{name}_page.rs").write_text(page)
    candidate = section(rules, "pub struct PurchaseCandidate", "/// One served request")
    (out / "candidate.rs").write_text(candidate)
    (out / "Cargo.toml").write_text(f"""
[package]
name = "oval-engine-comparison"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "engines"
path = "main.rs"
[dependencies]
parser = {{ path = "{ROOT}/bot/parser" }}
scraper = "0.26"
serde = {{ version = "1", features = ["derive"] }}
serde_json = "1"
log = "0.4"
tracing = "0.1"
""")


if __name__ == "__main__":
    os.chdir(ROOT)
    with tempfile.TemporaryDirectory() as directory:
        prepare(Path(directory))
        subprocess.run(["cargo", "run", "--release", "--offline", "--target-dir", str(ROOT / "target"),
                        "--manifest-path", f"{directory}/Cargo.toml"], check=True)
