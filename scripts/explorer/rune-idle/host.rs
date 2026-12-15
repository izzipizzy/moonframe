// Scratch-only entry point to the same end-of-frame decision as window/draw.rs.
// No compositor, window animation, presentation cache or display link.
pub fn inbox_decision<S: 'static>(rt: &crate::Runtime<S>) -> (bool, String) {
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: wgpu::TextureFormat::Bgra8UnormSrgb,
        width: 800,
        height: 600,
        present_mode: wgpu::PresentMode::AutoVsync,
        desired_maximum_frame_latency: 2,
        alpha_mode: wgpu::CompositeAlphaMode::Opaque,
        view_formats: vec![],
        color_space: Default::default(),
    };
    let idle = Presented::settle(&mut None, rt, &config, rt.animating, None, false, false);
    let why = crate::runtime::AnimSource::names(rt.anim_sources).join("+");
    (idle, why)
}
