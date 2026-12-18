//! Storm lighting shares one shadow and one result volume at every quality.
use super::prepare::{buf, buffer, compiled, sampler, tex};
use super::{Kernel, LIGHT, SHADOW, grid};
use thrum_render::runtime::DeviceSite;

pub(super) struct Lighting {
    slab: Kernel,
    diffusion: Option<Diffusion>,
}

struct Diffusion {
    cells: wgpu::Buffer,
    seed: Kernel,
    sweeps: [Kernel; 2],
    finish: Kernel,
}

fn scratch_bytes(device: &DeviceSite) -> Option<u64> {
    // Each half-grid sweep launches eight pairs in x. The seed can
    // have a shallow tail, but the sweeps never address those cells.
    const {
        assert!(grid::SIZE[0].is_multiple_of(16));
    }
    let bytes = 8 * grid::SIZE.into_iter().map(u64::from).product::<u64>();
    let limits = device.limits();
    (bytes <= limits.max_buffer_size && bytes <= limits.max_storage_buffer_binding_size)
        .then_some(bytes)
}

impl Lighting {
    pub(super) fn prepare(
        device: &DeviceSite,
        params: &wgpu::Buffer,
        [mid, lit]: [&wgpu::TextureView; 2],
        [shallow, bright, ice]: [&wgpu::TextureView; 3],
        [filter, repeat]: [&wgpu::Sampler; 2],
        ground: &wgpu::Texture,
        storm: bool,
    ) -> (Self, Kernel) {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(LIGHT),
            source: wgpu::ShaderSource::Wgsl(grid::lighting_shader().into()),
        });
        let ground = ground.create_view(&wgpu::TextureViewDescriptor::default());
        let entries = [
            buf(0, params),
            tex(1, mid),
            sampler(2, filter),
            tex(3, lit),
            tex(5, shallow),
            sampler(6, repeat),
            tex(7, bright),
            tex(8, &ground),
            tex(9, ice),
        ];
        let slab = compiled(device, LIGHT, "illuminate", &module, &[], &entries);
        let shadow = compiled(
            device,
            SHADOW,
            "shadow",
            &module,
            &[],
            &[
                buf(0, params),
                tex(1, mid),
                sampler(2, filter),
                tex(5, shallow),
                sampler(6, repeat),
                tex(9, ice),
                tex(4, &ground),
            ],
        );
        let diffusion = if storm { scratch_bytes(device) } else { None }.map(|bytes| {
            let cells = buffer(
                device,
                "storm diffusion",
                bytes,
                wgpu::BufferUsages::STORAGE,
            );
            let mut initial = entries.to_vec();
            initial.push(buf(10, &cells));
            let seed = compiled(device, LIGHT, "start_diffusion", &module, &[], &initial);
            let step = |name| {
                compiled(
                    device,
                    LIGHT,
                    name,
                    &module,
                    &[],
                    &[buf(0, params), tex(1, mid), tex(3, lit), buf(10, &cells)],
                )
            };
            Diffusion {
                seed,
                sweeps: ["diffuse_red", "diffuse_black"].map(step),
                finish: step("finish_diffusion"),
                cells,
            }
        });
        (Self { slab, diffusion }, shadow)
    }

    pub(super) fn scratch(&self) -> Option<&wgpu::Buffer> {
        self.diffusion.as_ref().map(|d| &d.cells)
    }

    pub(super) fn encode(&self, pass: &mut wgpu::ComputePass<'_>, groups: [u32; 3], diffuse: bool) {
        let mut run = |k: &Kernel, [x, y, z]: [u32; 3]| {
            pass.set_pipeline(&k.pipeline);
            pass.set_bind_group(0, &k.group, &[]);
            pass.dispatch_workgroups(x, y, z);
        };
        let Some(d) = self.diffusion.as_ref().filter(|_| diffuse) else {
            run(&self.slab, groups);
            return;
        };
        let [w, h, n] = grid::SIZE;
        run(&d.seed, groups);
        for _ in 0..3 {
            for sweep in &d.sweeps {
                run(sweep, [w / 16, h / 4, n / 4]);
            }
        }
        run(&d.finish, [w / 8, h / 4, n / 4]);
    }
}
