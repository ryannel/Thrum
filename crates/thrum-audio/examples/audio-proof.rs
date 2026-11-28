//! Silent native reference driver. The module build reads its sample bits on a mismatch.

use std::{
    error::Error,
    io::{self, Write},
};

use thrum_audio::diagnostics::{Digest, ReferenceRun};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().ok_or("missing mode")?;
    let mut output = io::BufWriter::new(io::stdout().lock());
    match mode.as_str() {
        "reference" | "reference-bits" => {
            let frames = args.next().ok_or("missing pull size")?.parse()?;
            reference(frames, mode == "reference-bits", &mut output)?;
        }
        _ => return Err("expected reference or reference-bits".into()),
    }
    output.flush()?;
    Ok(())
}

fn reference(frames: usize, bits: bool, result: &mut impl Write) -> io::Result<()> {
    if !(1..=4096).contains(&frames) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "pull size must be in 1 to 4096",
        ));
    }
    let mut output = vec![0.0; 8192];
    let mut reference = ReferenceRun::default();
    let mut digest = Digest::default();
    while reference.remaining() != 0 {
        let count = reference.pull(&mut output[..frames * 2]);
        let samples = &output[..count * 2];
        if bits {
            for sample in samples {
                writeln!(result, "{:08x}", sample.to_bits())?;
            }
        } else {
            digest.write(samples);
        }
    }
    if !bits {
        writeln!(result, "{:016x}", digest.finish())?;
    }
    Ok(())
}
