//! Explicit local manifests. No path discovery, network fetch or implicit updates.
use anyhow::{ensure, Context, Result};
use llm_guard_core::{CompiledScanner, EffectivePack, PackLayer, PackPin, RulePack};
use serde::Deserialize;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    layers: Vec<Layer>,
    #[serde(default)]
    disable: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    #[serde(default, deserialize_with = "file_name")]
    file: Option<PathBuf>,
    pin: PackPin,
    #[serde(default)]
    overrides: Vec<String>,
}

fn file_name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<PathBuf>, D::Error> {
    let file = PathBuf::deserialize(d)?;
    if file.as_os_str().is_empty() {
        return Err(serde::de::Error::custom("empty path"));
    }
    Ok(Some(file))
}

fn read(path: &Path, remaining: &mut usize) -> Result<Vec<u8>> {
    ensure!(path.is_file(), "expected a local regular file");
    let file = File::open(path).context("could not open rule source")?;
    ensure!(file.metadata()?.is_file(), "expected a local regular file");
    let mut bytes = Vec::new();
    file.take(*remaining as u64 + 1).read_to_end(&mut bytes)?;
    *remaining = remaining
        .checked_sub(bytes.len())
        .context("rule source byte limit exceeded")?;
    Ok(bytes)
}

fn load(path: Option<&Path>, remaining: &mut usize) -> Result<RulePack> {
    match path {
        Some(p) => Ok(RulePack::from_json(&read(p, remaining)?)?),
        None => Ok(RulePack::bundled()?),
    }
}

pub fn print_pin(file: Option<&Path>) -> Result<()> {
    let mut remaining = 5 * 1024 * 1024;
    use std::io::Write;
    writeln!(
        std::io::stdout(),
        "{}",
        serde_json::to_string_pretty(&load(file, &mut remaining)?.pin()?)?
    )?;
    Ok(())
}

pub fn compile(path: &Path) -> Result<CompiledScanner> {
    let mut remaining = 5 * 1024 * 1024;
    let mut manifest_limit = 256 * 1024;
    let bytes = read(path, &mut manifest_limit)?;
    remaining -= bytes.len();
    let manifest: Manifest =
        serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("invalid pack manifest"))?;
    ensure!(
        manifest.schema_version == 1 && (1..=16).contains(&manifest.layers.len()),
        "invalid manifest version or layer count"
    );
    let dir = path.parent().context("missing manifest directory")?;
    let mut inputs = Vec::new();
    for layer in manifest.layers {
        let local = layer.file.map(|p| dir.join(p));
        inputs.push(PackLayer {
            pack: load(local.as_deref(), &mut remaining)?,
            pin: layer.pin,
            overrides: layer.overrides,
        });
    }
    let pack = EffectivePack::compose(inputs, &manifest.disable)?;
    Ok(CompiledScanner::builder().build_composed(&pack)?)
}
