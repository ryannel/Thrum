//! A shallow layer underneath the travelling weather. Its direct-light
//! footprint follows the viewer on a snapped world grid. The view integral
//! and all lit receivers consume the same shadow and weather publication.

mod graph;
mod setup;

use super::{EnvironmentProducts, Kernel};
use crate::{GroundField, GroundProducts, ground::lighting::LightTable, layer::light::Hemisphere};
use std::sync::Arc;
use thrum_cloud_model::{State, Surface};
use thrum_render::{
    atmosphere::{GroundBandMapping, ViewVolumeMediumTarget},
    contribution::ContributionFrame,
};

use crate::ground::{band::PASS as SUN, medium::PASS as MEDIUM};

pub(super) struct Mist {
    field: GroundField,
    phases: LightTable,
    hemisphere: Hemisphere,
    ambient: wgpu::Buffer,
    window: wgpu::Buffer,
    settings: wgpu::Buffer,
    band: wgpu::Texture,
    target: ViewVolumeMediumTarget,
    rays: wgpu::BindGroup,
    sun: Kernel,
    medium: Kernel,
    top: f32,
    pub(super) active: bool,
}

fn window([x, _, z]: [f32; 3], top_m: f32) -> GroundBandMapping {
    // At 2 m spacing the lake has several cells across each billow.
    // Recentring never moves a node and fades across eight cells.
    let low = |a: f32| 2. * (a * 0.5).round() - 64.;
    let (a, b) = (low(x), low(z));
    GroundBandMapping {
        region: [a, b, a + 128., b + 128.],
        top_m,
        border_m: 16.,
        padding: [0.; 2],
    }
}

impl Mist {
    pub(super) fn products(&self) -> GroundProducts {
        GroundProducts {
            band: self.band.clone(),
            medium: self.target.clone(),
        }
    }

    pub(super) fn work(&self, state: Option<&State>) -> (f32, usize) {
        state
            .filter(|_| self.active)
            .map_or((0., 0), |s| self.field.work(s))
    }

    pub(super) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        frame: &ContributionFrame,
        state: Option<&State>,
        surface: Option<Arc<Surface>>,
        quality: u32,
    ) -> u64 {
        // Missing or incompatible publications must not leave the last
        // bank frozen in the scene. The clear dispatch still fills both
        // shared products, including the optical depth of the sky above.
        let mut bytes = self.window.size() + self.settings.size();
        self.active = false;
        if let (Some(state), Some(environment)) = (state, frame.environment) {
            let replaced = surface.map_or(Ok(false), |s| self.field.update_surface(queue, s));
            let radius = environment.true_sun.angular_radius_radians;
            let tables = self.phases.upload_frame(queue, radius);
            if let (Ok(changed), Ok(written)) = (replaced, tables) {
                if changed {
                    self.top = self.field.local_top();
                    bytes += u64::from(self.field.surface.width())
                        * u64::from(self.field.surface.height())
                        * 16;
                }
                let travel = state.display_travel(
                    f64::from(frame.time.display_phase),
                    frame.time.tick_duration.as_secs_f64(),
                    frame.history_reset,
                );
                self.field.set_sun_angular_radius(radius);
                bytes += written + self.field.upload_frame(queue, state, travel);
                self.active = self.field.has_active_rows();
            }
        }
        let [light, view] = match quality {
            0 => [4u32, 2],
            1 => [7, 4],
            _ => [11, 7],
        };
        let params = [u32::from(self.active), light, view, 0];
        queue.write_buffer(
            &self.window,
            0,
            bytemuck::bytes_of(&window(frame.camera, self.top)),
        );
        queue.write_buffer(&self.settings, 0, bytemuck::bytes_of(&params));
        bytes
    }

    pub(super) fn encode(
        &self,
        index: usize,
        pass: &mut wgpu::ComputePass<'_>,
        environment: &EnvironmentProducts,
        side: usize,
    ) {
        let size = if index == 0 {
            pass.set_pipeline(&self.sun.pipeline);
            pass.set_bind_group(0, &self.sun.group, &[]);
            self.band.size()
        } else {
            self.hemisphere.encode(pass, environment, side);
            pass.set_pipeline(&self.medium.pipeline);
            pass.set_bind_group(0, &self.rays, &[]);
            pass.set_bind_group(1, &self.medium.group, &[]);
            self.target.coefficients.size()
        };
        pass.dispatch_workgroups(
            size.width.div_ceil(8),
            size.height.div_ceil(8),
            size.depth_or_array_layers,
        );
    }
}
