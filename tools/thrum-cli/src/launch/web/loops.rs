//! Lets a page notice a loop that never ends.
//!
//! A page has one thread, so nothing runs beside a rule that does not come back. Therefore every loop
//! of the game's own code gets a few instructions here, after the game is compiled: they count its
//! rounds, and now and then call the engine, which reads the clock (`fault/dev/page.rs` in the engine).
//! The compiler can put such calls in too, but only as a call in every round, which made the tightest
//! loops twenty times slower.
//!
//! A program with an instruction that is not known here stays as it is, and its page then only notices
//! the loops that end.

/// The engine's function that reads the clock. It returns the rounds until its next call.
pub(in crate::launch) const LOOK: &str = "thrum_look";
/// The rounds before the first call. One more would need a second byte, or the program reads it as a
/// number below zero, which is four thousand million rounds.
const ROUNDS: u8 = 63;
/// The number of the stack's end, by the name it is exported under.
const STACK: &str = "__stack_pointer";
/// The bytes to leave below the stack's end while the engine is called, 256 as an instruction holds it.
/// A function that calls no other keeps up to 128 there without moving the end, and the engine would
/// write over them.
const SPARED: [u8; 2] = [0x80, 0x02];

/// The same program with the loops of these crates counted, or nothing if it can't be read.
pub(super) fn counted(wasm: &[u8], crates: &[String]) -> Option<Vec<u8>> {
    let marks: Vec<_> = crates
        .iter()
        .flat_map(|name| {
            let name = name.replace('-', "_");
            [format!("{}{name}", name.len()), format!("{name}::")]
        })
        .collect();
    let sections = sections(wasm)?;
    let find = |id: u8| sections.iter().find(|section| section.id == id);
    let imports = find(2).map_or(Some(Imports::default()), |it| imports(it.body))?;
    let exports = find(7)?.body;
    let look = exported(exports, 0, LOOK)?;
    let stack = exported(exports, 3, STACK)?;
    let globals = Reader(find(6)?.body).number()?;
    let count = u32::try_from(imports.globals + globals).ok()?;
    let own = own_functions(&sections, &marks)?;
    let mut out = wasm[..8].to_vec();
    for section in &sections {
        let body = match section.id {
            6 => {
                let mut rest = Reader(section.body);
                let globals = rest.number()?;
                let mut body = Vec::with_capacity(section.body.len() + 8);
                write(&mut body, globals + 1);
                body.extend(rest.0);
                // An i32 that changes, and begins with the rounds before the first call.
                body.extend([0x7f, 1, 0x41, ROUNDS, 0x0b]);
                body
            }
            10 => code(section.body, imports.functions, &own, [look, stack, count])?,
            _ => section.body.to_vec(),
        };
        out.push(section.id);
        write(&mut out, body.len() as u64);
        out.extend(body);
    }
    Some(out)
}

struct Section<'a> {
    id: u8,
    body: &'a [u8],
}

fn sections(wasm: &[u8]) -> Option<Vec<Section<'_>>> {
    let mut rest = Reader(wasm.strip_prefix(b"\0asm\x01\0\0\0")?);
    let mut sections = Vec::new();
    while !rest.0.is_empty() {
        let id = rest.byte()?;
        let length = rest.number()?;
        let body = rest.take(length)?;
        sections.push(Section { id, body });
    }
    Some(sections)
}

#[derive(Default)]
struct Imports {
    functions: u64,
    globals: u64,
}

fn imports(body: &[u8]) -> Option<Imports> {
    let mut rest = Reader(body);
    let mut found = Imports::default();
    for _ in 0..rest.number()? {
        rest.name()?;
        rest.name()?;
        match rest.byte()? {
            0 => {
                rest.number()?;
                found.functions += 1;
            }
            1 => {
                rest.byte()?;
                rest.limits()?;
            }
            2 => rest.limits()?,
            3 => {
                rest.take(2)?;
                found.globals += 1;
            }
            _ => return None,
        }
    }
    Some(found)
}

/// The index of the export of this kind and name.
fn exported(body: &[u8], wanted: u8, name: &str) -> Option<u32> {
    let mut rest = Reader(body);
    for _ in 0..rest.number()? {
        let found = rest.name()?;
        let kind = rest.byte()?;
        let index = rest.number()?;
        if found == name.as_bytes() && kind == wanted {
            return u32::try_from(index).ok();
        }
    }
    None
}

/// The functions whose names hold one of these marks, in order.
fn own_functions(sections: &[Section<'_>], marks: &[String]) -> Option<Vec<u64>> {
    let names = sections.iter().filter(|section| section.id == 0);
    let mut names = names.filter_map(|section| {
        let mut rest = Reader(section.body);
        (rest.name()? == b"name").then_some(rest)
    });
    let mut rest = names.next()?;
    while !rest.0.is_empty() {
        let kind = rest.byte()?;
        let length = rest.number()?;
        let mut part = Reader(rest.take(length)?);
        if kind != 1 {
            continue;
        }
        let mut own = Vec::new();
        for _ in 0..part.number()? {
            let index = part.number()?;
            let name = String::from_utf8_lossy(part.name()?);
            if marks.iter().any(|mark| name.contains(mark.as_str())) {
                own.push(index);
            }
        }
        own.sort_unstable();
        return Some(own);
    }
    None
}

fn code(
    body: &[u8],
    imported: u64,
    own: &[u64],
    [look, stack, count]: [u32; 3],
) -> Option<Vec<u8>> {
    let with = |opcode: u8, index: u32| {
        let mut instruction = vec![opcode];
        write(&mut instruction, index.into());
        instruction
    };
    let (get, set, ask) = (with(0x23, count), with(0x24, count), with(0x10, look));
    let (end, to_end) = (with(0x23, stack), with(0x24, stack));
    let spared = |opcode: u8| [&end, &[0x41][..], &SPARED, &[opcode], &to_end].concat();
    // When none is left, the engine says how many there are now. Then take one.
    let none_left = [0x45, 0x04, 0x40];
    let less_one = [0x41, 1, 0x6b];
    let begins = [
        &get,
        &none_left[..],
        &spared(0x6b),
        &ask,
        &set,
        &spared(0x6a),
        &[0x0b],
        &get,
        &less_one,
        &set,
    ]
    .concat();

    let mut rest = Reader(body);
    let functions = rest.number()?;
    let mut out = Vec::with_capacity(body.len() + body.len() / 32);
    write(&mut out, functions);
    for index in imported..imported + functions {
        let length = rest.number()?;
        let function = rest.take(length)?;
        if own.binary_search(&index).is_err() {
            write(&mut out, length);
            out.extend(function);
            continue;
        }
        let counted = function_with(function, &begins)?;
        write(&mut out, counted.len() as u64);
        out.extend(counted);
    }
    Some(out)
}

/// A function with these instructions at the start of every round of its loops.
fn function_with(function: &[u8], begins: &[u8]) -> Option<Vec<u8>> {
    let mut rest = Reader(function);
    for _ in 0..rest.number()? {
        rest.number()?;
        // The numbers, vectors and plain references have types of one byte.
        (rest.byte()? >= 0x6f).then_some(())?;
    }
    let mut out = Vec::with_capacity(function.len() + 64);
    let mut copied = 0;
    while !rest.0.is_empty() {
        let opcode = rest.byte()?;
        rest.pass(opcode)?;
        if opcode == 0x03 {
            let here = function.len() - rest.0.len();
            out.extend(&function[copied..here]);
            out.extend(begins);
            copied = here;
        }
    }
    out.extend(&function[copied..]);
    Some(out)
}

fn write(out: &mut Vec<u8>, mut number: u64) {
    loop {
        let byte = (number & 0x7f) as u8;
        number >>= 7;
        if number == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

/// What is left to read.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|byte| byte[0])
    }

    fn take(&mut self, length: u64) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(usize::try_from(length).ok()?)?;
        self.0 = rest;
        Some(taken)
    }

    /// A number without a sign. One with a sign has the same length, for whoever only passes it.
    fn number(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..70).step_by(7) {
            let byte = self.byte()?;
            number |= u64::from(byte & 0x7f).checked_shl(shift).unwrap_or(0);
            if byte & 0x80 == 0 {
                return Some(number);
            }
        }
        None
    }

    fn name(&mut self) -> Option<&'a [u8]> {
        let length = self.number()?;
        self.take(length)
    }

    fn limits(&mut self) -> Option<()> {
        let flags = self.byte()?;
        self.number()?;
        if flags & 1 != 0 {
            self.number()?;
        }
        Some(())
    }

    fn memory(&mut self) -> Option<()> {
        // A memory other than the first has its own number.
        if self.number()? & 0x40 != 0 {
            self.number()?;
        }
        self.number()?;
        Some(())
    }

    /// Pass what follows this instruction's first byte.
    fn pass(&mut self, opcode: u8) -> Option<()> {
        match opcode {
            0x00 | 0x01 | 0x05 | 0x0b | 0x0f | 0x1a | 0x1b | 0x45..=0xc4 | 0xd1 => {}
            0x02..=0x04 | 0x0c | 0x0d | 0x10 | 0x12 | 0x20..=0x26 | 0x3f..=0x42 | 0xd0 | 0xd2 => {
                self.number()?;
            }
            0x0e => {
                for _ in 0..=self.number()? {
                    self.number()?;
                }
            }
            0x11 | 0x13 => {
                self.number()?;
                self.number()?;
            }
            0x1c => {
                self.name()?;
            }
            0x28..=0x3e => self.memory()?,
            0x43 => {
                self.take(4)?;
            }
            0x44 => {
                self.take(8)?;
            }
            0xfc => match self.number()? {
                0..=7 => {}
                9 | 11 | 13 | 15..=17 => {
                    self.number()?;
                }
                8 | 10 | 12 | 14 => {
                    self.number()?;
                    self.number()?;
                }
                _ => return None,
            },
            0xfd => match self.number()? {
                0..=11 | 92 | 93 => self.memory()?,
                12 | 13 => {
                    self.take(16)?;
                }
                21..=34 => {
                    self.byte()?;
                }
                84..=91 => {
                    self.memory()?;
                    self.byte()?;
                }
                14..=275 => {}
                _ => return None,
            },
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two functions that loop for ever, one of the game's and one of a package's, and the engine's.
    fn program() -> Vec<u8> {
        let mut wasm = b"\0asm\x01\0\0\0".to_vec();
        let mut section = |id: u8, body: &[u8]| {
            wasm.push(id);
            write(&mut wasm, body.len() as u64);
            wasm.extend(body);
        };
        section(1, &[2, 0x60, 0, 0, 0x60, 0, 1, 0x7f]);
        section(3, &[3, 0, 0, 1]);
        section(6, &[1, 0x7f, 1, 0x41, 0, 0x0b]);
        let mut exports = vec![2, 10];
        exports.extend(LOOK.as_bytes());
        exports.extend([0, 2, 15]);
        exports.extend(STACK.as_bytes());
        exports.extend([3, 0]);
        section(7, &exports);
        let endless = [7, 0, 0x03, 0x40, 0x0c, 0, 0x0b, 0x0b];
        let mut code = vec![3];
        code.extend(endless);
        code.extend(endless);
        code.extend([4, 0, 0x41, 5, 0x0b]);
        section(10, &code);
        let mut names = vec![2, 0, 9];
        names.extend(b"5marsh4go");
        names.extend([1, 8]);
        names.extend(b"4rand2go");
        let mut custom = vec![4];
        custom.extend(b"name");
        custom.push(1);
        custom.push(u8::try_from(names.len()).unwrap());
        custom.extend(names);
        section(0, &custom);
        wasm
    }

    #[test]
    fn only_the_games_own_loops_are_counted() {
        let wasm = program();
        let counted = counted(&wasm, &["marsh".to_owned()]).expect("a program that can be read");
        // The engine's function is number 2, the stack's end global 0, and the new global number 1.
        let round = [
            &[0x03, 0x40, 0x23, 1, 0x45, 0x04, 0x40][..],
            &[0x23, 0, 0x41, 0x80, 2, 0x6b, 0x24, 0],
            &[0x10, 2, 0x24, 1],
            &[0x23, 0, 0x41, 0x80, 2, 0x6a, 0x24, 0],
            &[0x0b, 0x23, 1, 0x41, 1, 0x6b, 0x24, 1, 0x0c, 0, 0x0b, 0x0b],
        ]
        .concat();
        let rounds = |code: &[u8]| counted.windows(code.len()).filter(|at| *at == code).count();
        assert_eq!(rounds(&round), 1);
        assert_eq!(
            rounds(&[0x03, 0x40, 0x0c, 0, 0x0b, 0x0b]),
            1,
            "the package's loop"
        );
        assert_eq!(
            rounds(&[2, 0x7f, 1, 0x41, 0, 0x0b, 0x7f, 1, 0x41, 63, 0x0b]),
            1
        );
        assert_eq!(sections(&counted).map(|all| all.len()), Some(6));
        assert_eq!(super::counted(&wasm[..wasm.len() - 1], &[]), None);
    }
}
