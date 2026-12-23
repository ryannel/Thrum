//! Load a rebuilt game library from memory, the way a JIT compiler does.
//!
//! macOS scans each new program file the first time it is mapped, one file at a time for the whole
//! Mac: a quarter of a second when nothing else is starting, and seconds while other builds are.
//! `dlopen` waits in that queue. Pages this process writes itself have no file to scan.
//!
//! This handles what the tool's own link step makes: one library in the older rebase and bind
//! format, against libraries the host already has. [`Plan::read`] refuses anything else before a
//! constructor has run, and the caller then uses `dlopen`.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    sync::{
        LazyLock, Mutex, PoisonError,
        atomic::{AtomicPtr, Ordering},
    },
};

use super::{RTLD_NOW, dlopen, dlsym};

/// Why this library needs `dlopen`, in words for the reload reply.
type Refusal = String;

const RTLD_NOLOAD: c_int = 0x10;
/// `RTLD_DEFAULT`: search the host and every library it started with, in the order they loaded.
const EVERYTHING: *mut c_void = std::ptr::without_provenance_mut(usize::MAX - 1);
const READ: c_int = 1;
const WRITE: c_int = 2;
const EXECUTE: c_int = 4;
const PRIVATE_ANONYMOUS: c_int = 0x1002;

#[expect(
    unsafe_code,
    reason = "macOS memory and image-list calls that place a rebuilt library without a file"
)]
unsafe extern "C" {
    fn mmap(
        at: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        from: i64,
    ) -> *mut c_void;
    fn munmap(at: *mut c_void, len: usize) -> c_int;
    fn mprotect(at: *mut c_void, len: usize, prot: c_int) -> c_int;
    fn sys_icache_invalidate(at: *mut c_void, len: usize);
    fn _dyld_image_count() -> u32;
    fn _dyld_get_image_name(index: u32) -> *const c_char;
}

struct Segment {
    address: usize,
    memory: usize,
    file: usize,
    bytes: usize,
    protection: c_int,
}

#[derive(Clone, Copy, Default)]
struct Range {
    address: usize,
    size: usize,
}

struct Bind {
    at: usize,
    symbol: CString,
    /// The one-based library to look in, or none for a search of everything loaded.
    library: Option<usize>,
    addend: usize,
    optional: bool,
}

/// Everything needed to place a library, read from its bytes before anything is mapped.
struct Plan {
    size: usize,
    segments: Vec<Segment>,
    libraries: Vec<String>,
    rebases: Vec<usize>,
    binds: Vec<Bind>,
    constructors: Vec<Range>,
    constructor_offsets: Vec<Range>,
    compact_unwind: Range,
    dwarf_unwind: Range,
    entry: usize,
}

/// A bounds-checked read position in the library's bytes.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

fn malformed() -> Refusal {
    "its file is cut short or malformed".to_owned()
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], at: usize) -> Self {
        Self { bytes, at }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], Refusal> {
        let end = self.at.checked_add(len).ok_or_else(malformed)?;
        let found = self.bytes.get(self.at..end).ok_or_else(malformed)?;
        self.at = end;
        Ok(found)
    }

    fn byte(&mut self) -> Result<u8, Refusal> {
        Ok(self.take(1)?[0])
    }

    fn word(&mut self) -> Result<u32, Refusal> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes(bytes.try_into().expect("four bytes")))
    }

    fn half(&mut self) -> Result<usize, Refusal> {
        usize::try_from(self.word()?).map_err(|_| malformed())
    }

    fn long(&mut self) -> Result<usize, Refusal> {
        let bytes = self.take(8)?;
        usize::try_from(u64::from_le_bytes(bytes.try_into().expect("eight bytes")))
            .map_err(|_| malformed())
    }

    fn name(&mut self) -> Result<&'a str, Refusal> {
        let bytes = self.take(16)?;
        let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(16);
        std::str::from_utf8(&bytes[..end]).map_err(|_| malformed())
    }

    fn text(&mut self) -> Result<&'a CStr, Refusal> {
        let rest = self.bytes.get(self.at..).ok_or_else(malformed)?;
        let text = CStr::from_bytes_until_nul(rest).map_err(|_| malformed())?;
        self.at += text.count_bytes() + 1;
        Ok(text)
    }

    /// A LEB128 number and the bits it used. The caller decides about the sign.
    fn leb(&mut self) -> Result<(u64, u32, bool), Refusal> {
        let (mut value, mut shift) = (0_u64, 0_u32);
        loop {
            let byte = self.byte()?;
            if shift < 64 {
                value |= u64::from(byte & 0x7f) << shift;
            }
            shift += 7;
            if byte & 0x80 == 0 {
                return Ok((value, shift, byte & 0x40 != 0));
            }
        }
    }

    /// Offsets wrap: the linker writes a step backwards as a very large unsigned number.
    fn unsigned(&mut self) -> Result<usize, Refusal> {
        usize::try_from(self.leb()?.0).map_err(|_| malformed())
    }

    fn signed(&mut self) -> Result<usize, Refusal> {
        let (mut value, shift, negative) = self.leb()?;
        if negative && shift < 64 {
            value |= u64::MAX << shift;
        }
        usize::try_from(value).map_err(|_| malformed())
    }
}

const POINTER: usize = size_of::<usize>();

/// Where the current fixup points, as the opcode stream moves it.
struct Cursor<'a> {
    segments: &'a [Segment],
    segment: usize,
    offset: usize,
}

impl Cursor<'_> {
    fn seek(&mut self, segment: u8, offset: usize) {
        (self.segment, self.offset) = (usize::from(segment), offset);
    }

    fn step(&mut self, by: usize) {
        self.offset = self.offset.wrapping_add(by);
    }

    fn address(&self) -> Result<usize, Refusal> {
        let segment = self.segments.get(self.segment).ok_or_else(malformed)?;
        if segment.protection & WRITE == 0 {
            return Err("it needs changes inside its program code".to_owned());
        }
        if self
            .offset
            .checked_add(POINTER)
            .is_none_or(|end| end > segment.memory)
        {
            return Err(malformed());
        }
        Ok(segment.address + self.offset)
    }
}

fn rebases(bytes: &[u8], segments: &[Segment]) -> Result<Vec<usize>, Refusal> {
    let mut found = Vec::new();
    let mut read = Reader::new(bytes, 0);
    let mut at = Cursor {
        segments,
        segment: 0,
        offset: 0,
    };
    while read.at < bytes.len() {
        let code = read.byte()?;
        let small = usize::from(code & 0x0f);
        // Each arm gives how many pointers follow and the extra step after each.
        let (count, skip) = match code & 0xf0 {
            0x00 => break,
            0x10 if small == 1 => continue,
            0x20 => {
                let offset = read.unsigned()?;
                at.seek(code & 0x0f, offset);
                continue;
            }
            0x30 => {
                at.step(read.unsigned()?);
                continue;
            }
            0x40 => {
                at.step(small * POINTER);
                continue;
            }
            0x50 => (small, 0),
            0x60 => (read.unsigned()?, 0),
            0x70 => (1, read.unsigned()?),
            0x80 => (read.unsigned()?, read.unsigned()?),
            _ => return Err("it uses a relocation this loader does not know".to_owned()),
        };
        for _ in 0..count {
            found.push(at.address()?);
            at.step(skip.wrapping_add(POINTER));
        }
    }
    Ok(found)
}

fn binds(
    bytes: &[u8],
    segments: &[Segment],
    lazy: bool,
    found: &mut Vec<Bind>,
) -> Result<(), Refusal> {
    let mut read = Reader::new(bytes, 0);
    let mut at = Cursor {
        segments,
        segment: 0,
        offset: 0,
    };
    let (mut symbol, mut library, mut addend, mut optional) = (c"", Some(0), 0, false);
    while read.at < bytes.len() {
        let code = read.byte()?;
        let small = usize::from(code & 0x0f);
        let (count, skip) = match code & 0xf0 {
            // The lazy list ends each entry with this code; the other ends with the first.
            0x00 if lazy => continue,
            0x00 => break,
            0x10 => {
                library = Some(small);
                continue;
            }
            0x20 => {
                library = Some(read.unsigned()?);
                continue;
            }
            // Minus two in four bits: the tool's own link leaves every symbol to a search.
            0x30 if small == 0xe => {
                library = None;
                continue;
            }
            0x40 => {
                optional = small & 1 != 0;
                symbol = read.text()?;
                continue;
            }
            0x50 if small == 1 => continue,
            0x60 => {
                addend = read.signed()?;
                continue;
            }
            0x70 => {
                let offset = read.unsigned()?;
                at.seek(code & 0x0f, offset);
                continue;
            }
            0x80 => {
                at.step(read.unsigned()?);
                continue;
            }
            0x90 => (1, 0),
            0xa0 => (1, read.unsigned()?),
            0xb0 => (1, small * POINTER),
            0xc0 => (read.unsigned()?, read.unsigned()?),
            _ => return Err("it binds a symbol in a way this loader does not know".to_owned()),
        };
        for _ in 0..count {
            found.push(Bind {
                at: at.address()?,
                symbol: symbol.to_owned(),
                library,
                addend,
                optional,
            });
            at.step(skip.wrapping_add(POINTER));
        }
    }
    Ok(())
}

impl Plan {
    fn read(bytes: &[u8], entry: &str) -> Result<Self, Refusal> {
        const ARCHITECTURE: u32 = if cfg!(target_arch = "aarch64") {
            0x0100_000c
        } else {
            0x0100_0007
        };
        let mut head = Reader::new(bytes, 0);
        let (magic, processor) = (head.word()?, head.word()?);
        let variant = head.word()? & 0x00ff_ffff;
        let kind = head.word()?;
        // Variant 2 of the ARM processor signs its pointers.
        if magic != 0xfeed_facf
            || processor != ARCHITECTURE
            || kind != 6
            || (cfg!(target_arch = "aarch64") && variant != 0)
        {
            return Err("it is not a plain library for this processor".to_owned());
        }
        let commands = head.word()?;
        let mut plan = Self {
            size: 0,
            segments: Vec::new(),
            libraries: Vec::new(),
            rebases: Vec::new(),
            binds: Vec::new(),
            constructors: Vec::new(),
            constructor_offsets: Vec::new(),
            compact_unwind: Range::default(),
            dwarf_unwind: Range::default(),
            entry: 0,
        };
        let (mut fixups, mut symbols) = (None, None);
        let mut next = 32;
        for _ in 0..commands {
            let start = next;
            let mut read = Reader::new(bytes, start);
            let (command, length) = (read.word()?, read.half()?);
            next = start.checked_add(length).ok_or_else(malformed)?;
            match command {
                0x19 => plan.segment(&mut read)?,
                // The library's own name, symbol tables, versions, signature and search paths
                // change nothing about how it is placed.
                0x02 => symbols = Some(read.at),
                0x0b | 0x0d | 0x1b | 0x1d | 0x24 | 0x26 | 0x29 | 0x2a | 0x32 | 0x8000_001c => (),
                0x22 | 0x8000_0022 => fixups = Some(read.at),
                0x0c => {
                    let name = read.half()?;
                    let mut name = Reader::new(bytes, start + name);
                    let name = name.text()?.to_str().map_err(|_| malformed())?;
                    plan.libraries.push(name.to_owned());
                }
                0x8000_0034 => return Err("it uses chained fixups".to_owned()),
                other => return Err(format!("it has load command {other:#x}")),
            }
        }
        if plan.segments.first().is_none_or(|text| text.address != 0) {
            return Err("it does not start at address zero".to_owned());
        }
        plan.fixups(bytes, fixups.ok_or("it has no relocations to read")?)?;
        plan.entry = defined(bytes, symbols.ok_or_else(malformed)?, entry)?;
        Ok(plan)
    }

    fn segment(&mut self, read: &mut Reader<'_>) -> Result<(), Refusal> {
        let _name = read.name()?;
        let segment = Segment {
            address: read.long()?,
            memory: read.long()?,
            file: read.long()?,
            bytes: read.long()?,
            protection: {
                let _most = read.word()?;
                c_int::try_from(read.word()?).map_err(|_| malformed())?
            },
        };
        let sections = read.word()?;
        let _flags = read.word()?;
        let end = segment.address.checked_add(segment.memory);
        let end = end.ok_or_else(malformed)?;
        self.size = self.size.max(end);
        if segment.bytes > segment.memory {
            return Err(malformed());
        }
        for _ in 0..sections {
            let (name, _segment) = (read.name()?, read.name()?);
            let range = Range {
                address: read.long()?,
                size: read.long()?,
            };
            if range
                .address
                .checked_add(range.size)
                .is_none_or(|last| last > end)
            {
                return Err(malformed());
            }
            let _place = (read.word()?, read.word()?, read.word()?, read.word()?);
            let kind = read.word()? & 0xff;
            let _reserved = (read.word()?, read.word()?, read.word()?);
            if name.starts_with("__objc") || name.starts_with("__swift") {
                return Err("it declares Objective-C or Swift types".to_owned());
            }
            match kind {
                0x09 => self.constructors.push(range),
                0x16 => self.constructor_offsets.push(range),
                0x0a => return Err("it has destructors to run at exit".to_owned()),
                // Its own thread-local variables. Another library's, 0x14, are ordinary pointers.
                0x11 | 0x12 | 0x13 | 0x15 => {
                    return Err("it has thread-local variables".to_owned());
                }
                _ => (),
            }
            match name {
                "__unwind_info" => self.compact_unwind = range,
                "__eh_frame" => self.dwarf_unwind = range,
                _ => (),
            }
        }
        self.segments.push(segment);
        Ok(())
    }

    fn fixups(&mut self, bytes: &[u8], at: usize) -> Result<(), Refusal> {
        let mut read = Reader::new(bytes, at);
        let mut list = || -> Result<&[u8], Refusal> {
            let (at, size) = (read.half()?, read.half()?);
            Reader::new(bytes, at).take(size)
        };
        let (rebase, bind, weak, lazy) = (list()?, list()?, list()?, list()?);
        if !weak.is_empty() {
            return Err("it shares definitions with other libraries".to_owned());
        }
        self.rebases = rebases(rebase, &self.segments)?;
        binds(bind, &self.segments, false, &mut self.binds)?;
        binds(lazy, &self.segments, true, &mut self.binds)
    }
}

/// Where the library defines `name`, from its symbol table.
fn defined(bytes: &[u8], at: usize, name: &str) -> Result<usize, Refusal> {
    let mut read = Reader::new(bytes, at);
    let (table, count, strings) = (read.half()?, read.half()?, read.half()?);
    let mut read = Reader::new(bytes, table);
    for _ in 0..count {
        let text = read.half()?;
        let kind = read.take(4)?[0];
        let value = read.long()?;
        // Defined in a section and visible outside the library.
        if kind & 0x0f == 0x0f
            && Reader::new(bytes, strings + text).text()?.to_bytes() == name.as_bytes()
        {
            return Ok(value);
        }
    }
    Err(format!("it does not define {name}"))
}

/// A handle to a library the host has already loaded, by the name another library links it by.
#[expect(
    unsafe_code,
    reason = "read dyld's list of loaded images and take a handle to one of them"
)]
fn loaded(name: &str) -> Option<*mut c_void> {
    let handle = |path: &CStr| {
        // SAFETY: `path` is NUL-terminated, and `RTLD_NOLOAD` never maps a new image.
        let handle = unsafe { dlopen(path.as_ptr(), RTLD_NOW | RTLD_NOLOAD) };
        (!handle.is_null()).then_some(handle)
    };
    if name.starts_with('/') {
        return handle(&CString::new(name).ok()?);
    }
    // `@rpath/libthrum-1f.dylib`: the host resolved that search path when it started.
    let file = name.rsplit('/').next()?.as_bytes();
    // SAFETY: These calls only read dyld's image list. An index past its end gives null.
    let count = unsafe { _dyld_image_count() };
    for index in 0..count {
        // SAFETY: As above. The name lives as long as its image, and the engine never unloads.
        let path = unsafe { _dyld_get_image_name(index) };
        if path.is_null() {
            continue;
        }
        // SAFETY: A non-null image name is a NUL-terminated string owned by dyld.
        let path = unsafe { CStr::from_ptr(path) };
        if path.to_bytes().rsplit(|&byte| byte == b'/').next() == Some(file) {
            return handle(path);
        }
    }
    None
}

/// The address each bind stores, in order.
#[expect(
    unsafe_code,
    reason = "look up engine and system symbols in libraries the host already loaded"
)]
fn resolve(plan: &Plan) -> Result<Vec<usize>, Refusal> {
    let mut handles = Vec::new();
    for name in &plan.libraries {
        handles
            .push(loaded(name).ok_or_else(|| format!("it needs {name}, which is not loaded yet"))?);
    }
    let mut addresses = Vec::with_capacity(plan.binds.len());
    for bind in &plan.binds {
        let name = bind
            .symbol
            .to_bytes_with_nul()
            .strip_prefix(b"_")
            .and_then(|name| CStr::from_bytes_with_nul(name).ok());
        // Every lazy pointer is bound now, so the helper that binds one on its first call never runs.
        if bind.symbol.as_c_str() == c"dyld_stub_binder" {
            addresses.push(0);
            continue;
        }
        let handle = match bind.library {
            None => EVERYTHING,
            Some(library) => *library
                .checked_sub(1)
                .and_then(|index| handles.get(index))
                .ok_or("it looks a symbol up in a library it does not name")?,
        };
        let name = name.ok_or("it needs a symbol C code cannot name")?;
        // SAFETY: `handle` is a live dlopen handle or the default one, and `name` is NUL-terminated.
        let address = unsafe { dlsym(handle, name.as_ptr()) } as usize;
        if address == 0 && !bind.optional {
            return Err(format!("{} is missing", name.to_string_lossy()));
        }
        addresses.push(if address == 0 {
            0
        } else {
            address.wrapping_add(bind.addend)
        });
    }
    Ok(addresses)
}

/// Memory for a library, given back unless the library was placed.
struct Pages {
    base: *mut c_void,
    size: usize,
}

impl Pages {
    #[expect(unsafe_code, reason = "reserve fresh private pages for one library")]
    fn new(size: usize) -> Result<Self, Refusal> {
        // SAFETY: A new anonymous mapping at an address the kernel chooses overlaps nothing.
        let base = unsafe {
            mmap(
                std::ptr::null_mut(),
                size,
                READ | WRITE,
                PRIVATE_ANONYMOUS,
                -1,
                0,
            )
        };
        if base.is_null() || base as isize == -1 {
            return Err("macOS gave no memory for it".to_owned());
        }
        Ok(Self { base, size })
    }

    #[expect(
        unsafe_code,
        reason = "write a library into pages nothing else can see"
    )]
    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: The mapping is `size` readable, writable and zeroed bytes owned by `self`, and
        // `&mut self` makes this the only view of them. No protection has changed yet.
        unsafe { std::slice::from_raw_parts_mut(self.base.cast(), self.size) }
    }

    #[expect(
        unsafe_code,
        reason = "give each written segment the protection its library asks for"
    )]
    fn protect(&self, segment: &Segment) -> Result<(), Refusal> {
        if segment.memory == 0 {
            return Ok(());
        }
        let at = self.base.wrapping_byte_add(segment.address);
        // SAFETY: `Plan::read` keeps each segment inside `size`. Only this mapping's pages change,
        // and an ordinary process may make pages it wrote executable.
        let refused = unsafe { mprotect(at, segment.memory, segment.protection) } != 0;
        if refused {
            return Err(format!(
                "macOS refused its memory protection ({})",
                std::io::Error::last_os_error()
            ));
        }
        if segment.protection & EXECUTE != 0 {
            // SAFETY: The range was just written and is mapped readable.
            unsafe { sys_icache_invalidate(at, segment.memory) };
        }
        Ok(())
    }
}

impl Drop for Pages {
    #[expect(unsafe_code, reason = "return pages of a library that was refused")]
    fn drop(&mut self) {
        // SAFETY: `self` owns the whole mapping, and a refused library has no code running in it.
        unsafe { munmap(self.base, self.size) };
    }
}

/// What the unwinder needs to know about one placed library. Never freed: neither is the library.
struct Placed {
    base: usize,
    size: usize,
    compact: Range,
    dwarf: Range,
    next: *const Placed,
}

/// The placed libraries, newest first. A list only ever added to, so that the unwinder can read
/// it on any thread without a lock.
static PLACED: AtomicPtr<Placed> = AtomicPtr::new(std::ptr::null_mut());
/// Held by a thread that adds to [`PLACED`].
static ADDING: Mutex<()> = Mutex::new(());

/// `unw_dynamic_unwind_sections` in LLVM's `libunwind_ext.h`.
#[repr(C)]
struct UnwindSections {
    base: usize,
    dwarf: usize,
    dwarf_size: usize,
    compact: usize,
    compact_size: usize,
}

#[expect(
    unsafe_code,
    reason = "answer the system unwinder's question about an address in a placed library"
)]
extern "C" fn unwind_sections(address: usize, found: *mut UnwindSections) -> c_int {
    let mut next = PLACED.load(Ordering::Acquire).cast_const();
    // SAFETY: Each entry is a leaked box, published after it was written and never changed.
    while let Some(placed) = unsafe { next.as_ref() } {
        if address.wrapping_sub(placed.base) < placed.size {
            let start = |range: Range| {
                if range.size == 0 {
                    0
                } else {
                    placed.base + range.address
                }
            };
            // SAFETY: The unwinder passes a valid place for its answer.
            unsafe {
                found.write(UnwindSections {
                    base: placed.base,
                    dwarf: start(placed.dwarf),
                    dwarf_size: placed.dwarf.size,
                    compact: start(placed.compact),
                    compact_size: placed.compact.size,
                });
            }
            return 1;
        }
        next = placed.next;
    }
    0
}

/// Ask the system unwinder to include placed libraries, so that a panic in a rule unwinds to the
/// engine's `catch_unwind` as it does from a file. macOS 14 added the call.
#[expect(
    unsafe_code,
    reason = "find and call the system unwinder's registration for generated code"
)]
fn unwinder_ready() -> bool {
    type Finder = extern "C" fn(usize, *mut UnwindSections) -> c_int;
    static READY: LazyLock<bool> = LazyLock::new(|| {
        // SAFETY: The name is NUL-terminated and the default handle searches loaded images only.
        let found = unsafe {
            dlsym(
                EVERYTHING,
                c"__unw_add_find_dynamic_unwind_sections".as_ptr(),
            )
        };
        if found.is_null() {
            return false;
        }
        // SAFETY: libunwind declares this function as taking one finder and returning a status.
        let add: extern "C" fn(Finder) -> c_int = unsafe { std::mem::transmute(found) };
        add(unwind_sections) == 0
    });
    *READY
}

/// A library placed in memory whose constructors have not run.
#[derive(Debug)]
pub(super) struct Library {
    base: usize,
    constructors: Vec<usize>,
    entry: usize,
}

impl Library {
    /// Place `bytes` in memory. A refusal has changed nothing, so `dlopen` can follow it.
    pub(super) fn place(bytes: &[u8], entry: &str) -> Result<Self, Refusal> {
        let plan = Plan::read(bytes, entry)?;
        let addresses = resolve(&plan)?;
        if !unwinder_ready() {
            return Err("this macOS cannot unwind through it".to_owned());
        }
        let mut pages = Pages::new(plan.size)?;
        let base = pages.base as usize;
        let image = pages.bytes();
        for segment in &plan.segments {
            let source = Reader::new(bytes, segment.file).take(segment.bytes)?;
            image[segment.address..][..segment.bytes].copy_from_slice(source);
        }
        let pointer = |image: &[u8], at: usize| {
            usize::from_ne_bytes(image[at..][..POINTER].try_into().expect("a pointer"))
        };
        for &at in &plan.rebases {
            let moved = pointer(image, at).wrapping_add(base);
            image[at..][..POINTER].copy_from_slice(&moved.to_ne_bytes());
        }
        for (bind, address) in plan.binds.iter().zip(addresses) {
            image[bind.at..][..POINTER].copy_from_slice(&address.to_ne_bytes());
        }
        let mut constructors = Vec::new();
        for list in &plan.constructors {
            constructors.extend(
                (0..list.size / POINTER)
                    .map(|index| pointer(image, list.address + index * POINTER)),
            );
        }
        for list in &plan.constructor_offsets {
            let mut read = Reader::new(image, list.address);
            for _ in 0..list.size / 4 {
                constructors.push(base + read.half()?);
            }
        }
        for segment in &plan.segments {
            pages.protect(segment)?;
        }
        // From here the library stays for the life of the process, as one from `dlopen` does.
        let _kept = std::mem::ManuallyDrop::new(pages);
        let _adding = ADDING.lock().unwrap_or_else(PoisonError::into_inner);
        let placed = Box::into_raw(Box::new(Placed {
            base,
            size: plan.size,
            compact: plan.compact_unwind,
            dwarf: plan.dwarf_unwind,
            next: PLACED.load(Ordering::Acquire),
        }));
        PLACED.store(placed, Ordering::Release);
        Ok(Self {
            base,
            constructors,
            entry: plan.entry,
        })
    }

    /// Run the library's constructors, once, in the order the linker laid them out.
    #[expect(
        unsafe_code,
        reason = "run the constructors of a placed library as dyld does"
    )]
    pub(super) fn construct(&mut self) {
        type Constructor = extern "C" fn(c_int, *const c_void, *const c_void, *const c_void);
        for address in std::mem::take(&mut self.constructors) {
            // SAFETY: The linker listed this address as a constructor of the library, its code is
            // executable and its pointers are bound. dyld passes the same leading arguments.
            let run: Constructor = unsafe { std::mem::transmute(address) };
            run(0, std::ptr::null(), std::ptr::null(), std::ptr::null());
        }
    }

    pub(super) fn entry(&self) -> *mut c_void {
        std::ptr::with_exposed_provenance_mut(self.base + self.entry)
    }
}

#[cfg(test)]
mod tests;
