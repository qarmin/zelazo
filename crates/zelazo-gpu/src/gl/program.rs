use glow::HasContext;

use super::{GlLevel, cache};
use crate::error::GpuError;

pub(super) const WHOLE_VERTEX: &str = include_str!("whole.vert");

/// The corners of a quad as two triangles, in the unit square.
pub(super) const CORNERS: [[f32; 2]; 6] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]];
/// The attribute every program takes the corner from.
pub(super) const CORNER: u32 = 0;
/// The attributes after the corner that a scene quad has; the other programs have none.
pub(super) const QUAD_ATTRIBUTES: u32 = 7;

/// The shaders are one source for every level: these first lines define the words in which the levels differ.
fn header(level: GlLevel, fragment: bool) -> String {
    let version = match level {
        GlLevel::Gles3 => "#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp sampler2D;\n",
        GlLevel::Desktop => "#version 330 core\n",
        GlLevel::Gles2 => "#version 100\nprecision highp float;\n",
    };
    let words = match (level, fragment) {
        (GlLevel::Gles2, false) => {
            "#define ATTRIBUTE attribute\n#define TO_FRAGMENT varying\n#define SMOOTH_TO_FRAGMENT varying\n"
        }
        (GlLevel::Gles2, true) => {
            "#define FROM_VERTEX varying\n#define SMOOTH_FROM_VERTEX varying\n#define TEXTURE texture2D\n\
             #define o_color gl_FragColor\n\
             #define TEXEL(plane, at, size) texture2D(plane, ((at) + 0.5) / (size))\n#define PAIR ra\n"
        }
        (_, false) => "#define ATTRIBUTE in\n#define TO_FRAGMENT flat out\n#define SMOOTH_TO_FRAGMENT out\n",
        (_, true) => {
            "#define FROM_VERTEX flat in\n#define SMOOTH_FROM_VERTEX in\n#define TEXTURE texture\nout vec4 o_color;\n\
             #define TEXEL(plane, at, size) texelFetch(plane, ivec2(at), 0)\n#define PAIR rg\n"
        }
    };
    format!("{version}{words}")
}

/// A program of the two shaders, its attributes at the places their order in `attributes` gives them; loaded from
/// the program cache when it holds it, and put there when it is compiled.
pub(super) fn link(
    gl: &glow::Context,
    level: GlLevel,
    label: &str,
    shaders: (&str, &str),
    attributes: &[&str],
) -> Result<glow::Program, GpuError> {
    link_using(gl, (level, ""), label, shaders, attributes)
}

/// `link` with the fragment shader asking for `extension` (its name) before anything else.
pub(super) fn link_using(
    gl: &glow::Context,
    (level, extension): (GlLevel, &str),
    label: &str,
    (vertex, fragment): (&str, &str),
    attributes: &[&str],
) -> Result<glow::Program, GpuError> {
    let fragment_header = header(level, true);
    let fragment_header = match fragment_header.split_once('\n') {
        Some((version, rest)) if !extension.is_empty() => {
            format!("{version}\n#extension {extension} : require\n{rest}")
        }
        _ => fragment_header,
    };
    let sources = [
        format!("{}{vertex}", header(level, false)),
        format!("{fragment_header}{fragment}"),
    ];
    let file = cache::file_of(gl, level, [&sources[0], &sources[1]], attributes);
    if let Some(program) = file.as_deref().and_then(|file| cache::load(gl, file)) {
        return Ok(program);
    }
    let program = compile(gl, level, label, &sources, attributes)?;
    if let Some(file) = file {
        cache::store(gl, program, &file);
    }
    Ok(program)
}

fn compile(
    gl: &glow::Context,
    level: GlLevel,
    label: &str,
    [vertex, fragment]: &[String; 2],
    attributes: &[&str],
) -> Result<glow::Program, GpuError> {
    let failed = |stage: &str, log: String| GpuError::Gl(format!("the {label} {stage} was refused: {}", log.trim()));
    // SAFETY: the context is current (the module's contract); the shaders and the program are made here.
    unsafe {
        let program = gl.create_program().map_err(GpuError::Gl)?;
        let mut shaders = Vec::new();
        for (kind, stage, source) in [
            (glow::VERTEX_SHADER, "vertex shader", vertex),
            (glow::FRAGMENT_SHADER, "fragment shader", fragment),
        ] {
            let shader = gl.create_shader(kind).map_err(GpuError::Gl)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(failed(stage, gl.get_shader_info_log(shader)));
            }
            gl.attach_shader(program, shader);
            shaders.push(shader);
        }
        for (place, name) in attributes.iter().enumerate() {
            gl.bind_attrib_location(program, place as u32, name);
        }
        // OpenGL ES 2.0 hands out a binary of any program; the others may want to be told before linking.
        if level != GlLevel::Gles2 && cache::program_cache().is_some() {
            gl.program_binary_retrievable_hint(program, true);
        }
        gl.link_program(program);
        for shader in shaders {
            gl.detach_shader(program, shader);
            gl.delete_shader(shader);
        }
        if !gl.get_program_link_status(program) {
            return Err(failed("program", gl.get_program_info_log(program)));
        }
        Ok(program)
    }
}

/// The corners of the unit square for a program that covers the whole target with them, and the vertex array a
/// renderer keeps its attributes in where OpenGL has such objects (a core profile draws nothing without one).
pub(super) struct Corners {
    vertices: Option<glow::VertexArray>,
    buffer: glow::Buffer,
}

impl Corners {
    pub fn new(gl: &glow::Context, level: GlLevel) -> Result<Self, GpuError> {
        // SAFETY: the context is current (the module's contract); the objects are made here.
        unsafe {
            let vertices = match level {
                GlLevel::Gles2 => None,
                GlLevel::Gles3 | GlLevel::Desktop => Some(gl.create_vertex_array().map_err(GpuError::Gl)?),
            };
            let buffer = gl.create_buffer().map_err(GpuError::Gl)?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck::cast_slice(&CORNERS), glow::STATIC_DRAW);
            Ok(Self { vertices, buffer })
        }
    }

    /// Binds the vertex array, where there is one, and the corners as the only attribute: six vertices to draw.
    pub fn bind(&self, gl: &glow::Context) {
        // SAFETY: the context is current and made both objects (the module's contract).
        unsafe {
            // OpenGL ES 2.0 has no vertex array objects, and no function to bind one.
            if self.vertices.is_some() {
                gl.bind_vertex_array(self.vertices);
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
            gl.enable_vertex_attrib_array(CORNER);
            gl.vertex_attrib_pointer_f32(CORNER, 2, glow::FLOAT, false, 8, 0);
            // Without vertex array objects the attributes of the scene renderer would stay switched on.
            if self.vertices.is_none() {
                for attribute in 1..=QUAD_ATTRIBUTES {
                    gl.disable_vertex_attrib_array(attribute);
                }
            }
        }
    }
}
