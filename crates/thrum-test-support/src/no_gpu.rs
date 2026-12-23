/// A device that checks shaders, layouts and pipelines as any other does, and runs nothing. A test
/// whose subject is what the program makes, not what a GPU draws, needs no GPU with it. Keep the
/// queue: a device records nothing once its queue is gone.
///
/// # Panics
/// Fails if wgpu was built without it.
#[must_use]
pub fn device_without_gpu() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::NOOP,
        backend_options: wgpu::BackendOptions {
            noop: wgpu::NoopBackendOptions {
                enable: true,
                ..Default::default()
            },
            ..Default::default()
        },
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    pollster::block_on(async {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .expect("the adapter without a GPU");
        adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .expect("its device")
    })
}
