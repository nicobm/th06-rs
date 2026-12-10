//! Native platform backend: Wayland window/input via `winit`, Vulkan rendering
//! via `wgpu`. No SDL, no X11, no native build toolchain.
//!
//! Everything here is feature-gated (`vulkan`). With `--no-default-features`
//! the crate stays headless and its tests need no display or GPU.

use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;

use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::wayland::EventLoopBuilderExtWayland;
use winit::window::{Window, WindowAttributes, WindowLevel};

use crate::core::button;

const SHADER: &str = r#"
struct VertexInput {
    @location(0) position: vec4f,
    @location(1) uv: vec2f,
};
struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
    @location(1) uv: vec2f,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.position = vec4f(input.position.x, input.position.y, input.position.z, input.position.w);
    out.color = vec4f(input.uv.x, input.uv.y, 1.0, 1.0);
    out.uv = input.uv;
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4f {
    return input.color;
}

@group(0) @binding(0) var sprite_texture: texture_2d<f32>;
@group(0) @binding(1) var sprite_sampler: sampler;

@fragment
fn fs_textured(input: VertexOutput) -> @location(0) vec4f {
    return textureSample(sprite_texture, sprite_sampler, input.uv);
}
"#;

pub struct InputState {
    bits: AtomicU16,
    closing: AtomicBool,
}

impl InputState {
    fn new() -> Self {
        Self {
            bits: AtomicU16::new(0),
            closing: AtomicBool::new(false),
        }
    }

    #[must_use]
    pub fn bits(&self) -> u16 {
        self.bits.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn is_closing(&self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }
}

#[expect(
    deprecated,
    reason = "the window must exist before the event loop starts so wgpu can bind its surface"
)]
fn create_window(
    event_loop: &EventLoop<()>,
    attrs: WindowAttributes,
) -> Result<Window, winit::error::OsError> {
    event_loop.create_window(attrs)
}

#[must_use]
fn key_bit(key: KeyCode) -> u16 {
    match key {
        KeyCode::KeyZ | KeyCode::Space => button::TH_BUTTON_SHOOT,
        KeyCode::KeyX => button::TH_BUTTON_BOMB,
        KeyCode::ShiftLeft | KeyCode::ShiftRight => button::TH_BUTTON_FOCUS,
        KeyCode::Escape => button::TH_BUTTON_MENU,
        KeyCode::ArrowUp | KeyCode::KeyW => button::TH_BUTTON_UP,
        KeyCode::ArrowDown | KeyCode::KeyS => button::TH_BUTTON_DOWN,
        KeyCode::ArrowLeft | KeyCode::KeyA => button::TH_BUTTON_LEFT,
        KeyCode::ArrowRight | KeyCode::KeyD => button::TH_BUTTON_RIGHT,
        KeyCode::Enter => button::TH_BUTTON_ENTER,
        KeyCode::KeyQ => button::TH_BUTTON_Q,
        _ => 0,
    }
}

struct WaylandHandler {
    // Keeps the surface's window alive for as long as the event loop runs.
    _window: Arc<Window>,
    input: Arc<InputState>,
}

impl ApplicationHandler for WaylandHandler {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.input.closing.store(true, Ordering::Relaxed);
                event_loop.exit();
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        ..
                    },
                ..
            } => {
                let bit = key_bit(code);
                let bits = &self.input.bits;
                let current = bits.load(Ordering::Relaxed);
                let next = match state {
                    ElementState::Pressed => current | bit,
                    ElementState::Released => current & !bit,
                };
                bits.store(next, Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

pub struct VulkanBackend {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    pipeline: wgpu::RenderPipeline,
    textured_pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    input: Arc<InputState>,
    width: u32,
    height: u32,
    frames: AtomicU32,
    bgra: bool,
    /// Debug: `TH06_DUMP_FRAME=/path/out.rgba` dumps one rendered frame.
    dump_path: Option<std::path::PathBuf>,
}

impl VulkanBackend {
    fn pipeline(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        layout: &wgpu::PipelineLayout,
        textured: bool,
    ) -> wgpu::RenderPipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("th06-d3d8-compat"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        // D3DFVF_XYZRHW | D3DFVF_TEX1: 4 floats + 2 floats (0x18 bytes).
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 16,
                    shader_location: 1,
                },
            ],
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: if textured {
                Some("th06-d3d8-sprite")
            } else {
                Some("th06-d3d8-draw")
            },
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(vertex_layout)],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: if textured {
                    Some("fs_textured")
                } else {
                    Some("fs_main")
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    fn new(width: u32, height: u32, title: &str) -> Result<Self, String> {
        let owned_title = title.to_owned();
        let (tx, rx) = std::sync::mpsc::channel::<Result<Self, String>>();

        // `EventLoop` is not `Send`, so it must be created on the thread that
        // runs it. `with_any_thread(true)` allows that thread to be a worker.
        thread::Builder::new()
            .name("th06-wayland".to_owned())
            .spawn(move || {
                let setup = (|| -> Result<(Self, EventLoop<()>, Arc<Window>), String> {
                    let mut builder = EventLoop::builder();
                    builder.with_wayland().with_any_thread(true);
                    let event_loop = builder
                        .build()
                        .map_err(|e| format!("Wayland event loop: {e}"))?;

                    let mut attrs = WindowAttributes::default()
                        .with_title(&owned_title)
                        .with_inner_size(winit::dpi::PhysicalSize::new(width, height));
                    // Testing aid: lets `grim` capture the game window on a
                    // compositor where it would otherwise stay behind other
                    // windows. Normal runs ignore this variable.
                    if std::env::var_os("TH06_ALWAYS_ON_TOP").is_some() {
                        attrs = attrs.with_window_level(WindowLevel::AlwaysOnTop);
                    }
                    let window = Arc::new(
                        create_window(&event_loop, attrs)
                            .map_err(|e| format!("Wayland window: {e}"))?,
                    );

                    let mut instance_desc = wgpu::InstanceDescriptor::new_without_display_handle();
                    instance_desc.backends = wgpu::Backends::VULKAN;
                    let instance = wgpu::Instance::new(instance_desc);
                    let surface = instance
                        .create_surface(window.clone())
                        .map_err(|e| format!("Vulkan surface: {e}"))?;
                    let adapter = pollster::block_on(instance.request_adapter(
                        &wgpu::RequestAdapterOptions {
                            power_preference: wgpu::PowerPreference::HighPerformance,
                            compatible_surface: Some(&surface),
                            force_fallback_adapter: false,
                            apply_limit_buckets: false,
                        },
                    ))
                    .map_err(|e| format!("no Vulkan adapter: {e}"))?;
                    let (device, queue) =
                        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                            label: Some("th06-vulkan"),
                            required_features: wgpu::Features::empty(),
                            required_limits: wgpu::Limits::default(),
                            default_queue: wgpu::QueueDescriptor::default(),
                            experimental_features: wgpu::ExperimentalFeatures::default(),
                            memory_hints: wgpu::MemoryHints::default(),
                            trace: wgpu::Trace::Off,
                        }))
                        .map_err(|e| format!("Vulkan device: {e}"))?;

                    let config = surface
                        .get_default_config(&adapter, width, height)
                        .ok_or_else(|| "no Vulkan surface configuration".to_owned())?;
                    let format = config.format;
                    let mut config = config;
                    config.usage |= wgpu::TextureUsages::COPY_SRC;
                    surface.configure(&device, &config);
                    let bind_group_layout =
                        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                            label: Some("th06-sprite-bind-group"),
                            entries: &[
                                wgpu::BindGroupLayoutEntry {
                                    binding: 0,
                                    visibility: wgpu::ShaderStages::FRAGMENT,
                                    ty: wgpu::BindingType::Texture {
                                        sample_type: wgpu::TextureSampleType::Float {
                                            filterable: true,
                                        },
                                        view_dimension: wgpu::TextureViewDimension::D2,
                                        multisampled: false,
                                    },
                                    count: None,
                                },
                                wgpu::BindGroupLayoutEntry {
                                    binding: 1,
                                    visibility: wgpu::ShaderStages::FRAGMENT,
                                    ty: wgpu::BindingType::Sampler(
                                        wgpu::SamplerBindingType::Filtering,
                                    ),
                                    count: None,
                                },
                            ],
                        });
                    let pipeline_layout =
                        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                            label: None,
                            bind_group_layouts: &[Some(&bind_group_layout)],
                            immediate_size: 0,
                        });
                    let pipeline = Self::pipeline(&device, format, &pipeline_layout, false);
                    let textured_pipeline = Self::pipeline(&device, format, &pipeline_layout, true);
                    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                        mag_filter: wgpu::FilterMode::Linear,
                        min_filter: wgpu::FilterMode::Linear,
                        ..Default::default()
                    });

                    Ok((
                        Self {
                            device,
                            queue,
                            surface,
                            pipeline,
                            textured_pipeline,
                            bind_group_layout,
                            sampler,
                            input: Arc::new(InputState::new()),
                            width,
                            height,
                            frames: AtomicU32::new(0),
                            bgra: matches!(
                                format,
                                wgpu::TextureFormat::Bgra8Unorm
                                    | wgpu::TextureFormat::Bgra8UnormSrgb
                            ),
                            dump_path: std::env::var_os("TH06_DUMP_FRAME")
                                .map(std::path::PathBuf::from),
                        },
                        event_loop,
                        window,
                    ))
                })();

                match setup {
                    Ok((backend, event_loop, window)) => {
                        let input = backend.input.clone();
                        let _ = tx.send(Ok(backend));
                        let mut handler = WaylandHandler {
                            _window: window,
                            input,
                        };
                        let _ = event_loop.run_app(&mut handler);
                    }
                    Err(error) => {
                        let _ = tx.send(Err(error));
                    }
                }
            })
            .map_err(|e| format!("Wayland event thread: {e}"))?;

        rx.recv()
            .map_err(|e| format!("Wayland setup channel: {e}"))?
    }

    fn draw_textured(
        &self,
        vertices: &[u8],
        count: u32,
        rgba: &[u8],
        tex_width: u32,
        tex_height: u32,
        dump: bool,
    ) {
        if tex_width == 0 || tex_height == 0 || rgba.len() < (tex_width * tex_height * 4) as usize {
            return;
        }
        let bytes_per_row = ((tex_width * 4 + 255) / 256) * 256;
        let mut padded = vec![0u8; bytes_per_row as usize * tex_height as usize];
        for row in 0..tex_height as usize {
            let src = row * tex_width as usize * 4;
            let dst = row * bytes_per_row as usize;
            padded[dst..dst + tex_width as usize * 4]
                .copy_from_slice(&rgba[src..src + tex_width as usize * 4]);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("th06-anm-texture"),
            size: wgpu::Extent3d {
                width: tex_width,
                height: tex_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &padded,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(tex_height),
            },
            wgpu::Extent3d {
                width: tex_width,
                height: tex_height,
                depth_or_array_layers: 1,
            },
        );
        if let Ok(path) = std::env::var("TH06_DUMP_UPLOAD") {
            let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: padded.len() as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(bytes_per_row),
                        rows_per_image: Some(tex_height),
                    },
                },
                wgpu::Extent3d {
                    width: tex_width,
                    height: tex_height,
                    depth_or_array_layers: 1,
                },
            );
            self.queue.submit(std::iter::once(encoder.finish()));
            let (tx, rx) = std::sync::mpsc::channel();
            readback
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |result| {
                    let _ = tx.send(result);
                });
            let _ = self.device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            });
            if rx.recv().ok().and_then(Result::ok).is_some() {
                if let Ok(view) = readback.slice(..).get_mapped_range() {
                    let _ = std::fs::write(path, &view[..padded.len()]);
                }
                readback.unmap();
            }
        }
        let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let vertex_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("th06-anm-vertices"),
                contents: vertices,
                usage: wgpu::BufferUsages::VERTEX,
            });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.textured_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.draw(0..count, 0..1);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        if dump {
            self.dump_frame(&frame.texture);
        }
        self.queue.present(frame);
    }

    fn dump_frame(&self, texture: &wgpu::Texture) {
        let Some(path) = &self.dump_path else { return };
        let bytes_per_row = ((self.width * 4 + 255) / 256) * 256;
        let size = bytes_per_row * self.height;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("th06-frame-dump"),
            size: size as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        if rx.recv().ok().and_then(Result::ok).is_none() {
            return;
        }
        {
            let mapped = match buffer.slice(..).get_mapped_range() {
                Ok(mapped) => mapped,
                Err(_) => return,
            };
            let row_bytes = self.width as usize * 4;
            let mut tight = Vec::with_capacity(row_bytes * self.height as usize);
            for row in 0..self.height as usize {
                let start = row * bytes_per_row as usize;
                tight.extend_from_slice(&mapped[start..start + row_bytes]);
            }
            if self.bgra {
                for pixel in tight.chunks_exact_mut(4) {
                    pixel.swap(0, 2);
                }
            }
            let _ = std::fs::write(path, &tight);
        }
        buffer.unmap();
    }

    fn render(&self, color: u32, vertices: Option<(&[u8], u32)>, dump: bool) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let (r, g, b, a) = decode_color(color);
        let clear = wgpu::Color {
            r: f64::from(r),
            g: f64::from(g),
            b: f64::from(b),
            a: f64::from(a),
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some((bytes, count)) = vertices {
                let buffer = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("th06-d3d8-vertices"),
                        contents: bytes,
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                pass.set_pipeline(&self.pipeline);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..count, 0..1);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        if dump {
            self.dump_frame(&frame.texture);
        }
        self.queue.present(frame);
    }
}

#[must_use]
fn decode_color(color: u32) -> (f32, f32, f32, f32) {
    (
        f32::from(((color >> 16) & 0xff) as u8) / 255.0,
        f32::from(((color >> 8) & 0xff) as u8) / 255.0,
        f32::from((color & 0xff) as u8) / 255.0,
        f32::from(((color >> 24) & 0xff) as u8) / 255.0,
    )
}

static BACKEND: OnceLock<Mutex<Option<VulkanBackend>>> = OnceLock::new();

fn backend() -> Option<MutexGuard<'static, Option<VulkanBackend>>> {
    BACKEND.get_or_init(|| Mutex::new(None)).lock().ok()
}

/// Creates the Wayland window and Vulkan device. Idempotent.
pub fn init(width: u32, height: u32, title: &str) -> Result<(), String> {
    let mut guard = backend().ok_or_else(|| "platform mutex poisoned".to_owned())?;
    if guard.is_some() {
        return Ok(());
    }
    let created = VulkanBackend::new(width, height, title)?;
    *guard = Some(created);
    Ok(())
}

/// Copies the latest Wayland keyboard state into the game's input globals.
pub fn sync_input() {
    let Some(guard) = backend() else { return };
    let Some(backend) = guard.as_ref() else {
        return;
    };
    let mut current = backend.input.bits();
    if let Ok(keys) = std::env::var("TH06_DEBUG_KEYS") {
        for key in keys.split(',') {
            current |= match key.trim() {
                "up" => button::TH_BUTTON_UP,
                "down" => button::TH_BUTTON_DOWN,
                "left" => button::TH_BUTTON_LEFT,
                "right" => button::TH_BUTTON_RIGHT,
                "shoot" | "z" => button::TH_BUTTON_SHOOT,
                "bomb" | "x" => button::TH_BUTTON_BOMB,
                "menu" | "esc" => button::TH_BUTTON_MENU,
                _ => 0,
            };
        }
    }
    if std::env::var_os("TH06_DEBUG_KEYS").is_some() {
        crate::debug_print!("debug keys current={current:#x}\n");
    }
    let previous = crate::core::previous_frame_keys();
    let held = crate::core::count_frames_inputs_were_held();
    let mut eighth = 0u16;
    if current == previous {
        if held >= 30 {
            if held % 8 == 0 {
                eighth = 1;
            }
            if held >= 38 {
                crate::core::set_count_frames_inputs_were_held(30);
            }
        }
        crate::core::set_count_frames_inputs_were_held(held.wrapping_add(1));
    } else {
        crate::core::set_count_frames_inputs_were_held(0);
    }
    crate::core::set_frame_input(previous, current, eighth);
}

#[must_use]
pub fn is_closing() -> bool {
    backend()
        .and_then(|guard| guard.as_ref().map(|b| b.input.is_closing()))
        .unwrap_or(false)
}

/// `IDirect3DDevice8::Clear` bridge.
pub fn clear(color: u32) {
    let color = std::env::var("TH06_DEBUG_CLEAR")
        .ok()
        .and_then(|value| u32::from_str_radix(value.trim_start_matches("0x"), 16).ok())
        .unwrap_or(color);
    let Some(guard) = backend() else { return };
    if let Some(backend) = guard.as_ref() {
        backend.render(color, None, false);
    }
}

/// Emulates a `DrawPrimitiveUP(TRIANGLESTRIP)` call. `vertices` is raw
/// `XYZRHW | TEX1` data, 24 bytes per vertex.
pub fn draw_vertices(vertices: &[u8], count: u32) {
    let Some(guard) = backend() else { return };
    if let Some(backend) = guard.as_ref() {
        backend.render(0, Some((vertices, count)), false);
    }
}

/// Draws `XYZRHW | TEX1` vertices with a decoded ANM texture.
pub fn draw_textured_vertices(vertices: &[u8], count: u32, rgba: &[u8], width: u32, height: u32) {
    let Some(guard) = backend() else { return };
    if let Some(backend) = guard.as_ref() {
        backend.draw_textured(vertices, count, rgba, width, height, false);
    }
}

/// Debug variant of [`draw_textured_vertices`] that dumps the frame.
pub fn draw_textured_vertices_dump(
    vertices: &[u8],
    count: u32,
    rgba: &[u8],
    width: u32,
    height: u32,
) {
    let Some(guard) = backend() else { return };
    if let Some(backend) = guard.as_ref() {
        backend.draw_textured(vertices, count, rgba, width, height, true);
    }
}

/// Debug variant that dumps the rendered frame when `TH06_DUMP_FRAME` is set.
pub fn draw_vertices_dump(vertices: &[u8], count: u32) {
    let Some(guard) = backend() else { return };
    if let Some(backend) = guard.as_ref() {
        backend.render(0, Some((vertices, count)), true);
    }
}

/// `IDirect3DDevice8::Present` bridge; presentation happens on submit.
pub fn present() {
    // Presentation happens when `end_frame` submits its render pass.
}

/// One sprite queued during the draw chain.
#[derive(Clone)]
pub struct SpriteQuad {
    pub vertices: Vec<u8>,
    pub count: u32,
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

thread_local! {
    static SPRITE_BATCH: std::cell::RefCell<Vec<SpriteQuad>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

pub fn begin_frame() {
    SPRITE_BATCH.with(|batch| batch.borrow_mut().clear());
}

pub fn queue_sprite(quad: SpriteQuad) {
    SPRITE_BATCH.with(|batch| batch.borrow_mut().push(quad));
}

/// Draws every queued sprite in one render pass, then presents the frame.
pub fn end_frame() {
    let queued = SPRITE_BATCH.with(|batch| std::mem::take(&mut *batch.borrow_mut()));
    let Some(guard) = backend() else { return };
    let Some(backend) = guard.as_ref() else {
        return;
    };
    if queued.is_empty() {
        return;
    }

    let frame = match backend.surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(frame)
        | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
        _ => return,
    };
    let view = frame
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = backend
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut resources = Vec::new();
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&backend.textured_pipeline);
        for quad in &queued {
            if quad.width == 0
                || quad.height == 0
                || quad.rgba.len() < (quad.width * quad.height * 4) as usize
            {
                continue;
            }
            let bytes_per_row = ((quad.width * 4 + 255) / 256) * 256;
            let mut padded = vec![0u8; bytes_per_row as usize * quad.height as usize];
            for row in 0..quad.height as usize {
                let src = row * quad.width as usize * 4;
                let dst = row * bytes_per_row as usize;
                padded[dst..dst + quad.width as usize * 4]
                    .copy_from_slice(&quad.rgba[src..src + quad.width as usize * 4]);
            }
            let texture = backend.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("th06-anm-texture"),
                size: wgpu::Extent3d {
                    width: quad.width,
                    height: quad.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                texture_binding_view_dimension: None,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            backend.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &padded,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(quad.height),
                },
                wgpu::Extent3d {
                    width: quad.width,
                    height: quad.height,
                    depth_or_array_layers: 1,
                },
            );
            let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = backend
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &backend.bind_group_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&texture_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&backend.sampler),
                        },
                    ],
                });
            let vertex_buffer =
                backend
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("th06-anm-vertices"),
                        contents: &quad.vertices,
                        usage: wgpu::BufferUsages::VERTEX,
                    });
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.draw(0..quad.count, 0..1);
            resources.push((texture, texture_view, bind_group, vertex_buffer));
        }
    }
    backend.queue.submit(std::iter::once(encoder.finish()));
    let frame_no = backend.frames.fetch_add(1, Ordering::Relaxed);
    if backend.dump_path.is_some() && frame_no == 120 {
        backend.dump_frame(&frame.texture);
    }
    backend.queue.present(frame);
}
