use std::{env, fs, path::PathBuf};

use anyhow::Result;
use hypranki_app::handlers::openapi;

fn main() -> Result<()> {
    let json = serde_json::to_string_pretty(&openapi())?;
    if let Some(output) = env::args_os().nth(1).map(PathBuf::from) {
        if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        fs::write(&output, format!("{json}\n"))?;
    } else {
        println!("{json}");
    }
    Ok(())
}
