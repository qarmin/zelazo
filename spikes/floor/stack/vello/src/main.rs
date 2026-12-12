use vello::kurbo::{Affine, Circle};
use vello::peniko::{Color, Fill};
use vello::{AaConfig, RenderParams, Renderer, RendererOptions, Scene, wgpu};

fn main() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("adapter");
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).expect("device");
    let mut renderer = Renderer::new(&device, RendererOptions::default()).expect("vello");
    let mut scene = Scene::new();
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgb8(242, 140, 168), None, &Circle::new((128.0, 128.0), 80.0));
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: 256, height: 256, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let params = RenderParams { base_color: Color::BLACK, width: 256, height: 256, antialiasing_method: AaConfig::Area };
    renderer.render_to_texture(&device, &queue, &scene, &target.create_view(&Default::default()), &params).expect("render");
    println!("rendered");
}
