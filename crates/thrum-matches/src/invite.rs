pub(crate) const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

fn draw() -> Result<[u8; 8], getrandom::Error> {
    let mut entropy = [0; 5];
    getrandom::fill(&mut entropy)?;
    let [a, b, c, d, e] = entropy;
    let bits = u64::from_be_bytes([0, 0, 0, a, b, c, d, e]);
    Ok(std::array::from_fn(|i| {
        ALPHABET[((bits >> (35 - i * 5)) & 31) as usize]
    }))
}

pub(crate) fn normalize(input: &str) -> Option<[u8; 8]> {
    let mut code = [0; 8];
    let mut count = 0;
    for byte in input.bytes().filter(|byte| !matches!(byte, b'-' | b' ')) {
        let byte = byte.to_ascii_uppercase();
        if !ALPHABET.contains(&byte) {
            return None;
        }
        *code.get_mut(count)? = byte;
        count += 1;
    }
    (count == code.len()).then_some(code)
}

pub(crate) fn unique(
    mut exists: impl FnMut(&[u8; 8]) -> bool,
) -> Result<[u8; 8], getrandom::Error> {
    unique_with(draw, &mut exists)
}

pub(crate) fn unique_with<E>(
    mut draw: impl FnMut() -> Result<[u8; 8], E>,
    mut exists: impl FnMut(&[u8; 8]) -> bool,
) -> Result<[u8; 8], E> {
    loop {
        let candidate = draw()?;
        if !exists(&candidate) {
            return Ok(candidate);
        }
    }
}

#[cfg(test)]
mod tests;
