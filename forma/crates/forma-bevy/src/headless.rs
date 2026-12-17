//! Headless Bevy 0.18 offscreen `RenderTarget::Image` + synchronous GPU readback pipeline.
//!
//! Runs Bevy's full PBR + WGSL + Bloom + Tonemapping GPU renderer without creating a window
//! (`WindowPlugin { primary_window: None }` + `PipelinedRenderingPlugin` disabled), copying the
//! rendered `Rgba8UnormSrgb` image into a cached `MAP_READ` staging buffer synchronously on each
//! `app.update()` call so Forma can upload crisp GPU frames straight into `update_canvas_rgba`.

use bevy::app::{App, Plugin, TerminalCtrlCHandlerPlugin};
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::image::Image;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    Buffer, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, Extent3d,
    TexelCopyBufferInfo, TexelCopyBufferLayout, TextureDimension, TextureFormat, TextureUsages,
};
use bevy::render::renderer::{render_system, RenderDevice, RenderQueue};
use bevy::render::texture::GpuImage;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderPlugin, RenderSystems};
use bevy::window::{ExitCondition, WindowPlugin};
use std::sync::{Arc, Mutex};

/// Main-world resource describing the active offscreen render target and synchronous readback sink.
#[derive(Resource, Clone)]
pub struct HeadlessTarget {
    pub image: Handle<Image>,
    pub width: u32,
    pub height: u32,
    pub output: Arc<Mutex<Option<Vec<u8>>>>,
}

#[derive(Resource, Default)]
struct ExtractedHeadlessTarget {
    target: Option<HeadlessTarget>,
}

#[derive(Resource, Default)]
struct HeadlessStagingBuffer {
    buffer: Option<Buffer>,
    size: u64,
}

/// Plugin that copies the `HeadlessTarget` GPU texture back to CPU RGBA8 bytes synchronously
/// immediately after Bevy's render graph submits each frame.
pub struct HeadlessReadbackPlugin;

impl Plugin for HeadlessReadbackPlugin {
    fn build(&self, app: &mut App) {
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<ExtractedHeadlessTarget>()
                .init_resource::<HeadlessStagingBuffer>()
                .add_systems(ExtractSchedule, extract_headless_target)
                .add_systems(
                    Render,
                    readback_headless_target
                        .after(render_system)
                        .in_set(RenderSystems::Render),
                );
        }
    }
}

fn extract_headless_target(
    target: Extract<Option<Res<HeadlessTarget>>>,
    mut extracted: ResMut<ExtractedHeadlessTarget>,
) {
    extracted.target = target.as_ref().map(|r| (**r).clone());
}

fn align_bytes_per_row(width: u32) -> u32 {
    let unpadded = width.saturating_mul(4);
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    unpadded.div_ceil(align) * align
}

fn readback_headless_target(
    extracted: Res<ExtractedHeadlessTarget>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    mut staging: ResMut<HeadlessStagingBuffer>,
) {
    let Some(target) = &extracted.target else {
        return;
    };
    let Some(gpu_image) = gpu_images.get(&target.image) else {
        return;
    };
    let width = gpu_image.size.width;
    let height = gpu_image.size.height;
    if width == 0 || height == 0 {
        return;
    }

    let padded_bpr = align_bytes_per_row(width);
    let required_size = padded_bpr as u64 * height as u64;
    if staging.buffer.is_none() || staging.size < required_size {
        staging.buffer = Some(render_device.create_buffer(&BufferDescriptor {
            label: Some("forma_bevy_headless_readback"),
            size: required_size,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        }));
        staging.size = required_size;
    }
    let Some(buffer) = staging.buffer.as_ref() else {
        return;
    };

    let mut encoder = render_device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("forma_bevy_headless_copy_encoder"),
    });
    encoder.copy_texture_to_buffer(
        gpu_image.texture.as_image_copy(),
        TexelCopyBufferInfo {
            buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(height),
            },
        },
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    render_queue.submit([encoder.finish()]);

    let slice = buffer.slice(0..required_size);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = render_device.poll(wgpu::PollType::wait_indefinitely());

    if let Ok(Ok(())) = rx.recv() {
        let view = slice.get_mapped_range();
        let unpadded_bpr = (width * 4) as usize;
        let padded = padded_bpr as usize;
        let is_bgra = matches!(
            gpu_image.texture_format,
            TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb
        );
        let mut rgba = Vec::with_capacity(unpadded_bpr * height as usize);
        for row in 0..height as usize {
            let start = row * padded;
            let row_slice = &view[start..start + unpadded_bpr];
            if is_bgra {
                for px in row_slice.chunks_exact(4) {
                    rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
                }
            } else {
                rgba.extend_from_slice(row_slice);
            }
        }
        drop(view);
        buffer.unmap();
        if let Ok(mut slot) = target.output.lock() {
            *slot = Some(rgba);
        }
    } else {
        buffer.unmap();
    }
}

/// Allocates a Bevy offscreen `Image` suitable as both a `RenderTarget::Image` and `COPY_SRC`.
pub fn make_target_image(width: u32, height: u32) -> Image {
    let w = width.max(1);
    let h = height.max(1);
    let mut image = Image::new_fill(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::bevy_default(),
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
        | TextureUsages::COPY_DST
        | TextureUsages::COPY_SRC
        | TextureUsages::RENDER_ATTACHMENT;
    image
}

/// Builds a headless Bevy 0.18 `App` configured with full GPU PBR + Post-Processing + synchronous
/// offscreen readback (no window, no winit, no pipelined render lag).
pub fn build_headless_app(width: u32, height: u32) -> (App, Handle<Image>, Arc<Mutex<Option<Vec<u8>>>>) {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<PipelinedRenderingPlugin>()
            .disable::<TerminalCtrlCHandlerPlugin>(),
    );
    app.add_plugins(HeadlessReadbackPlugin);

    let output = Arc::new(Mutex::new(None));
    let image = make_target_image(width, height);
    let handle = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(image);

    app.insert_resource(HeadlessTarget {
        image: handle.clone(),
        width: width.max(1),
        height: height.max(1),
        output: output.clone(),
    });

    (app, handle, output)
}

/// Resizes an existing headless render target in place.
pub fn resize_headless_target(app: &mut App, width: u32, height: u32) {
    let w = width.max(1);
    let h = height.max(1);
    let handle = {
        let mut target = app.world_mut().resource_mut::<HeadlessTarget>();
        if target.width == w && target.height == h {
            return;
        }
        target.width = w;
        target.height = h;
        target.image.clone()
    };
    if let Some(img) = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .get_mut(&handle)
    {
        img.resize(Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        });
    }
}

/// Convenience helper for creating a `RenderTarget::Image` from a handle.
pub fn image_render_target(handle: Handle<Image>) -> RenderTarget {
    RenderTarget::Image(handle.into())
}
