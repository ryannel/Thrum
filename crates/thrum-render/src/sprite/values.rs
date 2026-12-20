//! Values a game gives its sprite shader (RENDER-2D mechanism 11): the two clocks every hook
//! may read as `thrum.time` and `thrum.scene_time`, and the fields of the one `Inputs` struct a
//! hook may declare, read as `inputs.<field>`.
//!
//! The engine owns the binding. One uniform buffer holds the clocks at its start and the
//! block of values at [`INPUTS_OFFSET`] (zero without clocks). The clocks are written when they change; the block is
//! packed in the layout of the shader the pass is drawing with and written whole when a byte
//! of it changed. Setting a value therefore compiles and creates nothing, and a hook reading neither has no buffer.

use super::SpriteShaderError;

/// The most fields one shader's `Inputs` may hold, a design constant like the eight sheet slots.
pub const MAX_SHADER_INPUTS: usize = 16;

/// The binding of the clocks in a hooked sprite pass.
pub(super) const CLOCKS_BINDING: u32 = 14;
/// The binding of the game's `Inputs` in a hooked sprite pass.
pub(super) const INPUTS_BINDING: u32 = 15;
/// Bytes of the clocks' binding: two seconds and two pad words.
pub(super) const CLOCKS_BYTES: u64 = 16;
/// Where the block of values begins in the buffer, at WebGPU's default uniform offset alignment.
pub(super) const INPUTS_OFFSET: u64 = 256;
/// Bytes of the block of values: sixteen fields of at most 16 bytes each.
pub(super) const INPUTS_BYTES: u64 = 256;
/// The block's length in memory.
const BLOCK: usize = 256;
const _: () = assert!(INPUTS_BYTES == BLOCK as u64 && CLOCKS_BYTES == 16);

/// The clocks every hook reads with no declaration of its own.
pub(super) const CLOCKS: &str = "struct ThrumClocks { time: f32, scene_time: f32, }\n\
@group(1) @binding(14) var<uniform> thrum: ThrumClocks;\n";
/// The game's values, declared only for a hook whose file declares `Inputs`.
pub(super) const INPUTS: &str = "@group(1) @binding(15) var<uniform> inputs: Inputs;\n";

/// One field of a shader's `Inputs`, where it lies in the block the pass binds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderInputField {
    /// The field's name in the shader.
    pub name: String,
    /// One for an `f32`, two to four for a `vec2<f32>` to a `vec4<f32>`.
    pub components: u8,
    /// Byte offset in the block, by WGSL's uniform layout.
    pub offset: u32,
}

impl ShaderInputField {
    /// The WGSL type of the field.
    #[must_use]
    pub const fn wgsl_type(&self) -> &'static str {
        match self.components {
            1 => "f32",
            2 => "vec2<f32>",
            3 => "vec3<f32>",
            _ => "vec4<f32>",
        }
    }
}

/// One value a game set for a field of its shader's `Inputs`, for one picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteShaderValue<'a> {
    /// The field's name.
    pub name: &'a str,
    /// One to four components; the value fills a field of the same width only.
    pub components: u8,
    /// The components, unused ones zero.
    pub value: [f32; 4],
}

/// A picture's clocks and the values its frame functions left for the scene's sprite shader.
#[derive(Clone, Copy, Debug, Default)]
pub struct SpritePictureShader<'a> {
    /// This screen's clock in seconds, which runs through a pause.
    pub time: f32,
    /// The scene's clock at the picture's own moment, which stands in a pause.
    pub scene_time: f32,
    /// The values set for the shader the scene draws with. A field with no value reads zero,
    /// and a value whose field the shader lacks, or has with another width, is left out.
    pub inputs: &'a [SpriteShaderValue<'a>],
}

/// Pack `values` into the block in `fields`' layout. A field with no value of its name and
/// width is zero, so a reload that renames or retypes a field starts it at zero and keeps the
/// rest.
pub fn pack_shader_inputs(
    fields: &[ShaderInputField],
    values: &[SpriteShaderValue<'_>],
    block: &mut [u8; BLOCK],
) {
    block.fill(0);
    for field in fields {
        let Some(value) = values
            .iter()
            .rev()
            .find(|value| value.name == field.name && value.components == field.components)
        else {
            continue;
        };
        let at = field.offset as usize;
        for (index, component) in value.value[..usize::from(field.components)]
            .iter()
            .enumerate()
        {
            block[at + 4 * index..at + 4 * index + 4].copy_from_slice(&component.to_le_bytes());
        }
    }
}

/// What a hook's file declares of the engine's values.
#[derive(Clone, Debug, Default)]
pub(super) struct Declared {
    /// Only changes to a clock this hook reads require a write.
    clocks: [bool; 2],
    /// The fields of its `Inputs`, `None` when it declares none.
    pub(super) inputs: Option<Vec<ShaderInputField>>,
}

/// The engine's declarations a hook's module is composed with, placed after the hook so its
/// lines keep their numbers.
pub(super) fn declarations(declared: &Declared) -> String {
    let mut text = String::new();
    if declared.clocks.contains(&true) {
        text.push_str(CLOCKS);
    }
    if declared.inputs.is_some() {
        text.push_str(INPUTS);
    }
    text
}

struct Token<'a> {
    text: &'a str,
    at: usize,
}

/// Read what a hook declares, refusing a binding of its own and any `Inputs` the engine
/// cannot bind, each at its place in the file.
pub(super) fn scan(name: &str, hook: &str) -> Result<Declared, SpriteShaderError> {
    let code = without_comments(hook);
    let tokens = tokens(&code);
    let refuse = |at: usize, message: String| {
        let before = &hook[..at];
        SpriteShaderError {
            file: name.into(),
            line: 1 + before.matches('\n').count(),
            column: 1 + before.rsplit('\n').next().unwrap_or("").chars().count(),
            message,
        }
    };
    let mut declared = Declared::default();
    let mut depth = 0_i32;
    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        match token.text {
            "{" => depth += 1,
            "}" => depth -= 1,

            "var" | "override" if depth == 0 => {
                return Err(refuse(
                    token.at,
                    "a sprite shader declares no binding or global of its own: the engine binds \
                     `thrum` and the file's `Inputs`"
                        .into(),
                ));
            }
            "@" if depth == 0
                && tokens
                    .get(index + 1)
                    .is_some_and(|next| matches!(next.text, "group" | "binding")) =>
            {
                return Err(refuse(
                    token.at,
                    "a sprite shader declares no binding of its own: the engine binds `thrum` \
                     and the file's `Inputs`"
                        .into(),
                ));
            }
            "struct"
                if depth == 0
                    && tokens
                        .get(index + 1)
                        .is_some_and(|next| next.text == "Inputs") =>
            {
                if declared.inputs.is_some() {
                    return Err(refuse(
                        token.at,
                        "a sprite shader declares one struct named Inputs".into(),
                    ));
                }
                let (fields, end) = inputs(&tokens, index + 2, &refuse)?;
                declared.inputs = Some(fields);
                index = end;
                continue;
            }
            _ => {}
        }
        index += 1;
    }
    declared.clocks = clock_reads(&tokens);
    Ok(declared)
}

// A pre-existing hook may own the name at module scope (even after its use), in
// a parameter or inside a nested block. Only free references need the engine global.
// Resolve on the same tokens in the browser, where the native validator isn't linked.
fn clock_reads(tokens: &[Token<'_>]) -> [bool; 2] {
    let mut reads = [false; 2];
    let mut depth = 0_i32;
    let mut shadow = None;
    let mut previous = "";
    for (i, token) in tokens.iter().enumerate() {
        match token.text {
            "{" => depth += 1,
            "}" => {
                if shadow == Some(depth) {
                    shadow = None;
                }
                depth -= 1;
            }
            "thrum" if previous != "." => {
                if depth == 0 && matches!(previous, "fn" | "const" | "struct" | "alias") {
                    return [false; 2];
                }
                let next = tokens.get(i + 1).map(|t| t.text);
                if depth == 0 && next == Some(":") {
                    shadow = Some(1);
                } else if matches!(previous, "let" | "var" | "const") {
                    shadow.get_or_insert(depth);
                } else if depth > 0 && shadow.is_none() && next != Some(":") {
                    match (next, tokens.get(i + 2).map(|t| t.text)) {
                        (Some("."), Some("time")) => reads[0] = true,
                        (Some("."), Some("scene_time")) => reads[1] = true,
                        _ => reads = [true; 2],
                    }
                }
            }
            _ => {}
        }
        previous = token.text;
    }
    reads
}

fn inputs(
    tokens: &[Token<'_>],
    mut index: usize,
    refuse: &dyn Fn(usize, String) -> SpriteShaderError,
) -> Result<(Vec<ShaderInputField>, usize), SpriteShaderError> {
    let expect = |index: usize, text: &str| {
        tokens
            .get(index)
            .filter(|token| token.text == text)
            .ok_or_else(|| {
                refuse(
                    tokens.get(index).map_or(0, |token| token.at),
                    format!("expected `{text}` in struct Inputs"),
                )
            })
    };
    expect(index, "{")?;
    index += 1;
    let mut fields: Vec<ShaderInputField> = Vec::new();
    let mut end = 0_u32;
    loop {
        let Some(token) = tokens.get(index) else {
            return Err(refuse(0, "struct Inputs is not closed".into()));
        };
        if token.text == "}" {
            return Ok((fields, index + 1));
        }
        if token.text == "@" {
            return Err(refuse(
                token.at,
                "a field of Inputs takes no attribute: the engine lays the fields out".into(),
            ));
        }
        if fields.len() == MAX_SHADER_INPUTS {
            return Err(refuse(
                token.at,
                format!("Inputs has more than {MAX_SHADER_INPUTS} fields"),
            ));
        }
        let field = token;
        expect(index + 1, ":")?;
        index += 2;
        let start = index;
        let mut angle = 0_i32;
        while let Some(token) = tokens.get(index) {
            match token.text {
                "<" => angle += 1,
                ">" => angle -= 1,
                "," | "}" if angle == 0 => break,
                _ => {}
            }
            index += 1;
        }
        let kind: String = tokens[start..index.min(tokens.len())]
            .iter()
            .map(|token| token.text)
            .collect();
        let (components, align, size) = match kind.as_str() {
            "f32" => (1, 4, 4),
            "vec2<f32>" | "vec2f" => (2, 8, 8),
            "vec3<f32>" | "vec3f" => (3, 16, 12),
            "vec4<f32>" | "vec4f" => (4, 16, 16),
            _ => {
                return Err(refuse(
                    field.at,
                    format!(
                        "field `{}` of Inputs is a `{kind}`: a field is an f32, a vec2<f32>, a \
                         vec3<f32> or a vec4<f32>",
                        field.text
                    ),
                ));
            }
        };
        if !field
            .text
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
        {
            return Err(refuse(
                field.at,
                "expected a field name in struct Inputs".into(),
            ));
        }
        let offset = end.div_ceil(align) * align;
        end = offset + size;
        fields.push(ShaderInputField {
            name: field.text.to_owned(),
            components,
            offset,
        });
        if tokens.get(index).is_some_and(|token| token.text == ",") {
            index += 1;
        }
    }
}

/// The text with each comment replaced by spaces, so every offset stays where it was.
fn without_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index..].starts_with(b"//") {
            while index < bytes.len() && bytes[index] != b'\n' {
                out[index] = b' ';
                index += 1;
            }
        } else if bytes[index..].starts_with(b"/*") {
            let mut depth = 0;
            while index < bytes.len() {
                if bytes[index..].starts_with(b"/*") {
                    depth += 1;
                    out[index] = b' ';
                    out[index + 1] = b' ';
                    index += 2;
                } else if bytes[index..].starts_with(b"*/") {
                    depth -= 1;
                    out[index] = b' ';
                    out[index + 1] = b' ';
                    index += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if bytes[index] != b'\n' {
                        out[index] = b' ';
                    }
                    index += 1;
                }
            }
        } else {
            index += 1;
        }
    }
    // Only ASCII bytes were replaced, by ASCII spaces, inside or after a comment's
    // ASCII delimiters, except bytes of multi-byte characters inside a comment.
    String::from_utf8(out).unwrap_or_else(|error| {
        String::from_utf8_lossy(error.as_bytes())
            .chars()
            .map(|c| if c == '\u{FFFD}' { ' ' } else { c })
            .collect()
    })
}

fn tokens(code: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut chars = code.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c.is_alphanumeric() || c == '_' {
            let mut end = at + c.len_utf8();
            while let Some(&(next, c)) = chars.peek() {
                if c.is_alphanumeric() || c == '_' {
                    end = next + c.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
            tokens.push(Token {
                text: &code[at..end],
                at,
            });
        } else {
            tokens.push(Token {
                text: &code[at..at + c.len_utf8()],
                at,
            });
        }
    }
    tokens
}

/// A hook's optional second group. Group zero stays compatible across every
/// scene and reload. The packed block exists only for a shader declaring Inputs.
pub(super) struct ShaderValues {
    pub(super) group: wgpu::BindGroup,
    buffer: wgpu::Buffer,
    clocks: Option<[f32; 4]>,
    block: Option<Box<[u8; BLOCK]>>,
}

impl Declared {
    fn inputs_offset(&self) -> u64 {
        if self.clocks.contains(&true) {
            INPUTS_OFFSET
        } else {
            0
        }
    }

    fn size(&self) -> u64 {
        if self.inputs.is_some() {
            self.inputs_offset() + INPUTS_BYTES
        } else if self.clocks.contains(&true) {
            CLOCKS_BYTES
        } else {
            0
        }
    }

    pub(super) fn prepare(
        &self,
        device: &crate::runtime::DeviceSite,
    ) -> Option<(
        crate::runtime::PipelineInput<wgpu::BindGroupLayout>,
        Box<ShaderValues>,
    )> {
        if self.size() == 0 {
            return None;
        }
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite shader values"),
            size: self.size(),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut layout = Vec::new();
        let mut entries = Vec::new();
        let mut bind = |binding, offset, size| {
            layout.push(crate::binding::uniform(
                binding,
                wgpu::ShaderStages::FRAGMENT,
                size,
            ));
            entries.push(wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset,
                    size: wgpu::BufferSize::new(size),
                }),
            });
        };
        if self.clocks.contains(&true) {
            bind(CLOCKS_BINDING, 0, CLOCKS_BYTES);
        }
        if self.inputs.is_some() {
            bind(INPUTS_BINDING, self.inputs_offset(), INPUTS_BYTES);
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite shader values"),
            entries: &layout,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprite shader values"),
            layout: &layout,
            entries: &entries,
        });
        Some((
            layout,
            Box::new(ShaderValues {
                buffer,
                group,
                clocks: None,
                block: self.inputs.as_ref().map(|_| Box::new([0; BLOCK])),
            }),
        ))
    }
}

impl ShaderValues {
    /// New WebGPU buffers read zero, so an unset block needs no initial write.
    pub(super) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        picture: SpritePictureShader<'_>,
        declared: &Declared,
    ) -> usize {
        let mut bytes = 0;
        if declared.clocks.contains(&true) {
            let clocks = [
                if declared.clocks[0] {
                    picture.time
                } else {
                    0.0
                },
                if declared.clocks[1] {
                    picture.scene_time
                } else {
                    0.0
                },
                0.0,
                0.0,
            ];
            if self.clocks != Some(clocks) {
                queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&clocks));
                self.clocks = Some(clocks);
                bytes += 16;
            }
        }
        if let (Some(fields), Some(block)) = (&declared.inputs, &mut self.block) {
            let mut scratch = [0; BLOCK];
            pack_shader_inputs(fields, picture.inputs, &mut scratch);
            if **block != scratch {
                queue.write_buffer(&self.buffer, declared.inputs_offset(), &scratch);
                **block = scratch;
                bytes += BLOCK;
            }
        }
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_follow_the_uniform_layout() {
        let declared = scan(
            "a.wgsl",
            "struct Inputs { a: f32, b: vec2<f32>, c: vec3f, d: f32, e: vec4<f32> }\n",
        )
        .unwrap();
        let offsets: Vec<_> = declared
            .inputs
            .unwrap()
            .iter()
            .map(|field| (field.name.clone(), field.offset))
            .collect();
        assert_eq!(
            offsets,
            [("a", 0), ("b", 8), ("c", 16), ("d", 28), ("e", 32)].map(|(n, o)| (n.into(), o))
        );
    }

    #[test]
    fn comments_hide_words() {
        let declared = scan("a.wgsl", "// thrum var\n/* struct Inputs { a: i32 } */\n").unwrap();
        assert!(declared.clocks == [false; 2] && declared.inputs.is_none());
    }

    #[test]
    fn hooks_owning_the_name_keep_both_original_compositions() {
        use crate::sprite::SpriteShader;
        for (prefix, body) in [
            (
                "fn thrum(x:f32)->f32 {return sin(x);}",
                "return s.color * thrum(s.world_xy.x);",
            ),
            ("const thrum = 0.5;", "return s.color * thrum;"),
            (
                "struct T { time:f32, }",
                "let thrum = T(0.5); return s.color * thrum.time;",
            ),
            ("struct T { thrum:f32, }", "return s.color * T(0.5).thrum;"),
            (
                "fn f(thrum:f32)->f32 {return thrum;}",
                "return s.color * f(0.5);",
            ),
            ("", "return s.color;"),
        ] {
            let code = format!("{prefix} fn shade_sprite(s:SpriteSample)->vec4f {{ {body} }}");
            let shader = SpriteShader::new("legacy", &code).unwrap();
            assert_eq!(shader.source(), SpriteShader::compose(&code));
            assert_eq!(shader.lit_source(), SpriteShader::compose_lit(&code));
            assert_eq!(scan("legacy", &code).unwrap().size(), 0);
        }
    }

    #[test]
    fn only_a_free_clock_reference_requests_a_binding() {
        let hook = "fn f(thrum:f32)->f32 {return thrum;}
            fn shade_sprite(s:SpriteSample)->vec4f {
                { let thrum = 1.0; }
                return s.color * thrum /* time */ . scene_time;
            }";
        crate::sprite::SpriteShader::new("clock", hook).unwrap();
        let declared = scan("clock", hook).unwrap();
        assert_eq!(declared.clocks, [false, true]);
        assert_eq!(declared.size(), CLOCKS_BYTES);
        let inputs = "struct Inputs { level:f32 }";
        assert_eq!(scan("inputs", inputs).unwrap().size(), INPUTS_BYTES);
        assert_eq!(
            scan("both", &format!("{inputs}{hook}")).unwrap().size(),
            INPUTS_OFFSET + INPUTS_BYTES
        );
    }
}
