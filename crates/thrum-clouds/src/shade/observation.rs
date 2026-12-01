//! On-demand handles to a single committed browser submission.

use std::sync::Arc;

use super::{Mailbox, Prepared, WeatherInput};
use crate::{
    RowStamp, WeatherVolumeKeys, WeatherVolumeVoxel, sun_path::ground_reference::GroundReference,
};

/// Submitted packed profiles and independently addressable model witnesses.
pub struct VolumeSubmission {
    /// GPU volume, with both keys for all parts and levels.
    pub profiles: wgpu::Buffer,
    /// Width, depth and packed layers of the atlas.
    pub extent: [u32; 3],
    /// Tick shown by every part.
    pub shown: u64,
    /// Key states and current blending weight per part.
    pub keys: Vec<WeatherVolumeKeys>,
    /// A set of interior and apron positions for both keys of each level.
    pub probes: Vec<(usize, u32, WeatherVolumeVoxel)>,
}

/// One submitted weather map and the Sun paths used to compose its ground field.
/// Copy the products on the supplied queue before the next render callback.
pub struct CloudSubmission {
    /// Device that owns all of this submission's resources.
    pub device: wgpu::Device,
    /// Queue that submitted the products.
    pub queue: wgpu::Queue,
    /// Generation of the submitted device.
    pub generation: u64,
    /// Authoritative state the submission selected.
    pub state: Arc<thrum_cloud_model::State>,
    /// Heaped form used by the submitted weather products.
    pub heaped_form: thrum_cloud_model::HeapedForm,
    /// The weather textures, in column, optical and identity order.
    pub weather: [wgpu::Texture; 3],
    /// Air-frame origin of each submitted weather level.
    pub weather_origins: Vec<[f64; 2]>,
    /// Source of every weather row.
    pub weather_rows: Vec<Vec<RowStamp>>,
    /// Weather volume at each part's recorded key states.
    pub volume: VolumeSubmission,
    /// Three retained optical-depth paths, near to far.
    pub sun: [wgpu::Texture; 3],
    /// Source of every Sun-path row.
    pub sun_rows: [Vec<RowStamp>; 3],
    /// Packed ground optical-depth field.
    pub ground: wgpu::Texture,
    /// First trace distance, opacity, sample count and traced flag when Sky is enabled.
    pub sky_front: Option<wgpu::Texture>,
    ground_reference: Option<GroundReference>,
}

impl CloudSubmission {
    /// Replay the ground slice at every row stamped with this submission's tick.
    /// The caller must drain the readback before allowing another submission.
    pub fn replay_ground_slices(&self) -> Option<&wgpu::Texture> {
        Some(self.ground_reference.as_ref()?.replay(
            &self.device,
            &self.queue,
            &self.sun_rows,
            self.state.tick(),
        ))
    }
}

#[derive(Default)]
pub(super) struct Observation {
    armed: Option<bool>,
    latest: Option<CloudSubmission>,
}

impl WeatherInput {
    /// Arm an inspection of the next submitted cloud products.
    pub fn observe_next_submission(&self, ground: bool) {
        if let Ok(mut input) = self.0.lock() {
            input.observation.armed = Some(ground);
            input.observation.latest = None;
        }
    }

    /// Take the armed submission, if there was one.
    pub fn take_submission(&self) -> Option<CloudSubmission> {
        self.0.lock().ok()?.observation.latest.take()
    }
}

impl Mailbox {
    pub(super) fn observe(
        &mut self,
        gpu: &mut Prepared,
        generation: u64,
        state: Option<Arc<thrum_cloud_model::State>>,
    ) {
        let Some(ground) = self.observation.armed.take() else {
            return;
        };
        if let Some(state) = state {
            let ground_reference = ground.then(|| {
                gpu.ground_reference
                    .get_or_insert_with(|| {
                        GroundReference::new(&gpu.device, &gpu.sun, &gpu.weather)
                    })
                    .clone()
            });
            let volume = &gpu.weather.volume;
            let Some((shown, keys)) = volume.keys() else {
                return;
            };
            let mut probes = Vec::new();
            for (keeper, keys) in keys.iter().enumerate() {
                let mut level = 0;
                while let Some([nx, ny, nz]) = volume.part_extent(level, keeper) {
                    for key in [keys.older_key, keys.newer_key] {
                        let key = u32::try_from(key).expect("bounded physical key");
                        for z in [0, nz / 4, nz / 2, 3 * nz / 4, nz - 1] {
                            for x in [0, nx / 4, nx / 2, 3 * nx / 4, nx - 1] {
                                for y in 0..ny {
                                    if let Some(voxel) = volume.voxel(level, keeper, key, [x, y, z])
                                    {
                                        probes.push((keeper, key, voxel));
                                    }
                                }
                            }
                        }
                    }
                    level += 1;
                }
            }
            let volume = VolumeSubmission {
                profiles: volume.profiles().clone(),
                extent: volume.packed_extent(),
                shown,
                keys,
                probes,
            };
            self.observation.latest = Some(CloudSubmission {
                device: gpu.device.clone(),
                queue: gpu.queue.clone(),
                generation,
                state,
                heaped_form: if gpu.weather.volume.local_volumes() {
                    thrum_cloud_model::HeapedForm::Plumes
                } else {
                    thrum_cloud_model::HeapedForm::Puffs
                },
                weather: gpu.weather.textures().clone(),
                weather_origins: gpu.weather.origins().to_vec(),
                weather_rows: gpu.weather.row_stamps().to_vec(),
                volume,
                sun: gpu.sun.products().clone(),
                sun_rows: gpu.sun.row_stamps().clone(),
                ground: gpu.sun.ground().clone(),
                ground_reference,
                sky_front: self.sky.as_ref().map(|sky| sky.fresh_front.clone()),
            });
        }
    }
}
