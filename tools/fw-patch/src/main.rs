//! `fw-patch <patch.conf>` builds a patched image in the `vendor/` folder next to the conf file.
//! It only reads and writes files. The stock file's size and sum and every old byte must match,
//! and nothing is written unless the result has the expected sum.

use std::path::Path;
use std::{env, fs, process::ExitCode};

fn sum16(data: &[u8]) -> u16 {
    data.iter()
        .fold(0, |sum, &b| sum.wrapping_add(u16::from(b)))
}

/// `02 AB` or, for a run of one value, `FF*34`.
fn bytes(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for token in text.split_whitespace() {
        let (hex, count) = token.split_once('*').unwrap_or((token, "1"));
        let byte = u8::from_str_radix(hex, 16).map_err(|_| format!("bad byte: {token}"))?;
        let count = count.parse().map_err(|_| format!("bad repeat: {token}"))?;
        out.extend(std::iter::repeat_n(byte, count));
    }
    Ok(out)
}

/// The offsets one line writes to. `*/addr` is that address in every 64 KiB bank: code an
/// 8051 runs from any bank has a copy in each.
fn offsets(at: &str, size: usize) -> Result<Vec<usize>, String> {
    let hex = |text| usize::from_str_radix(text, 16).map_err(|_| format!("bad offset: {at}"));
    match at.strip_prefix("*/") {
        Some(addr) => {
            let addr = hex(addr)?;
            Ok((0..size / 0x10000)
                .map(|bank| bank * 0x10000 + addr)
                .collect())
        }
        None => Ok(vec![hex(at)?]),
    }
}

/// Applies the conf's `patch = offset : old : new` lines to `image` and checks the sums.
fn patch(conf: &str, image: &mut [u8]) -> Result<(), String> {
    let number = |key: &str| {
        usize::from_str_radix(value(conf, key)?, 16).map_err(|_| format!("{key} is not hex"))
    };
    if image.len() != number("size")? || usize::from(sum16(image)) != number("stock_sum")? {
        return Err("the stock file has the wrong size or sum".into());
    }
    for line in values(conf, "patch") {
        let [at, old, new] = line.split(':').collect::<Vec<_>>()[..] else {
            return Err(format!("not `offset : old : new`: {line}"));
        };
        let (old, new) = (bytes(old)?, bytes(new)?);
        let at = offsets(at.trim(), image.len())?;
        if at.is_empty() {
            return Err(format!("nowhere to write: {line}"));
        }
        for at in at {
            let slot = image
                .get_mut(at..at + old.len())
                .filter(|slot| *slot == old && old.len() == new.len())
                .ok_or_else(|| format!("{at:#x}: old bytes don't match, or the lengths differ"))?;
            slot.copy_from_slice(&new);
        }
    }
    let (got, want) = (sum16(image), number("sum")?);
    if usize::from(got) != want {
        return Err(format!("the result sums to {got:04X}, not {want:04X}"));
    }
    Ok(())
}

fn values<'a>(conf: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    conf.lines()
        .filter_map(|line| line.split_once('='))
        .filter(move |(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim())
}

fn value<'a>(conf: &'a str, key: &'a str) -> Result<&'a str, String> {
    values(conf, key)
        .next()
        .ok_or_else(|| format!("the conf file has no {key}"))
}

fn run(conf_path: &Path) -> Result<String, String> {
    let read = |path: &Path| fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    let conf = String::from_utf8(read(conf_path)?).map_err(|e| e.to_string())?;
    let vendor = conf_path.parent().unwrap_or(Path::new(".")).join("vendor");
    let mut image = read(&vendor.join(value(&conf, "stock")?))?;
    patch(&conf, &mut image)?;
    let out = vendor.join(value(&conf, "out")?);
    fs::write(&out, &image).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!(
        "wrote {}, 16-bit sum {:04X}. Nothing was sent to a monitor.",
        out.display(),
        sum16(&image)
    ))
}

fn main() -> ExitCode {
    let Some(conf) = env::args_os().nth(1) else {
        eprintln!("usage: fw-patch <patch.conf>");
        return ExitCode::FAILURE;
    };
    match run(Path::new(&conf)) {
        Ok(done) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_only_what_matches() {
        let conf = "size = 4\nstock_sum = 01FF\nsum = 0006\npatch = 1 : FF*2 00 : 01 02 03";
        let stock = [0, 0xFF, 0xFF, 0];
        let mut image = [1, 0xFF, 0xFF, 0];
        assert!(patch(conf, &mut image).is_err(), "a different stock file");

        let conf = conf.replace("01FF", "01FE");
        let mut image = stock;
        patch(&conf, &mut image).unwrap();
        assert_eq!(image, [0, 1, 2, 3]);

        let mut image = stock;
        assert!(patch(&conf.replace("FF*2", "FE*2"), &mut image).is_err());
        assert_eq!(image, stock, "nothing changes when old bytes differ");
        assert!(patch(&conf.replace("0006", "0007"), &mut image).is_err());
    }

    #[test]
    fn a_star_offset_patches_every_bank() {
        let conf = "size = 20000\nstock_sum = 0002\nsum = 0004\npatch = */8000 : 01 : 02";
        let mut image = vec![0; 0x20000];
        (image[0x8000], image[0x18000]) = (1, 1);
        patch(conf, &mut image).unwrap();
        assert_eq!((image[0x8000], image[0x18000]), (2, 2));
    }
}
