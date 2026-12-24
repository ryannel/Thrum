//! The passes of a recording that draw into the Sun's maps.

use super::shadow::{self, CasterDraw, CasterDraws};
use super::{RenderError, SceneContext};
use crate::graph::CompiledPass;

impl SceneContext<'_> {
    /// Choose what this recording draws into the Sun's maps, once, before the first pass that
    /// reads the caster views.
    pub(super) fn record_sun(&mut self) -> Result<(), RenderError> {
        if self.sun.is_none() {
            let prepared = self.prepared;
            let (shadow, receivers) = prepared
                .shadow
                .as_ref()
                .zip(prepared.sun_receivers())
                .ok_or(RenderError::GraphPassMismatch)?;
            self.sun = Some(shadow.record(
                &prepared.caster_rows(),
                self.contribution.as_deref(),
                &receivers,
                prepared.cascade_casters(),
            ));
        }
        Ok(())
    }

    /// The caster list of every Sun map that is due, against the views this recording fits.
    pub(super) fn caster_cull(&mut self, pass: &CompiledPass) -> Result<(), RenderError> {
        self.record_sun()?;
        let sun = self.sun.as_ref().ok_or(RenderError::GraphPassMismatch)?;
        let (culling, _) = self
            .prepared
            .caster_culling
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let due = || (0..shadow::kept::SHEETS).filter(|&sheet| sun.patch(sheet).is_some());
        if due().next().is_none() {
            if let Some(timings) = self.timings.as_deref_mut() {
                timings.record_cleared_pass(self.generation, &pass.name, pass.timing)?;
            }
            return Ok(());
        }
        let result = culling.encode_layers(
            self.encoder,
            self.generation,
            pass,
            self.timings.as_deref_mut(),
            due(),
        );
        result?.then_some(()).ok_or(RenderError::GraphPassMismatch)
    }

    /// Draw what is due on one layer of the Sun's maps.
    pub(super) fn shadow(&mut self, index: usize, pass: &CompiledPass) -> Result<(), RenderError> {
        self.record_sun()?;
        let sun = self.sun.as_ref().ok_or(RenderError::GraphPassMismatch)?;
        let prepared = self.prepared;
        let shadow = prepared
            .shadow
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let target = self
            .target
            .shadow
            .as_ref()
            .ok_or(RenderError::GraphPassMismatch)?;
        let (cascade, _) = shadow::layer_sample(index, shadow::MAPS);
        let refracted = (index == shadow::HEIGHT_LAYER && shadow.has_refracted_view())
            .then_some(shadow::kept::REFRACTED);
        let arena = &prepared.mesh_arena;
        let buffers = arena.buffers().ok_or(RenderError::GraphPassMismatch)?;
        // Every admitted caster draws, on screen or not: the route's members,
        // or the cube over the physical rows.
        let (indices, base_vertex) = prepared.cube_draw.clone();
        let cube = [CasterDraw {
            bucket: 0,
            member_offset: 0,
            indices,
            base_vertex,
            instances: prepared.instance_upload.active_count(),
        }];
        // A contribution without caster bounds has selected no casters this frame.
        let contribution = self
            .contribution
            .as_deref()
            .filter(|contribution| contribution.shadow_bounds().is_some());
        let sheet_draw = |sheet: usize| -> Result<_, RenderError> {
            let Some(patch) = sun.patch(sheet) else {
                return Ok(None);
            };
            Ok(Some(shadow::SheetDraw {
                sheet,
                patch,
                casters: CasterDraws {
                    indices: &buffers.indices,
                    two_sided: prepared.instance_upload.two_sided_count() != 0,
                    members: prepared.shadow_members.as_ref(),
                    culled: match &prepared.caster_culling {
                        Some((culling, groups)) => Some(
                            groups
                                .get(sheet)
                                .zip(culling.lists().nth(sheet).map(|(_, args)| args))
                                .ok_or(RenderError::GraphPassMismatch)?,
                        ),
                        None => None,
                    },
                    draws: prepared.bucket_route.as_ref().map_or(&cube, |route| {
                        if sheet == shadow::HEIGHT_LAYER {
                            route.height_caster_draws()
                        } else {
                            route.caster_draws()
                        }
                    }),
                },
                contribution: contribution
                    .zip(sun.volume(sheet, index))
                    .map(|(entry, volume)| shadow::CasterContribution::Main(entry, volume)),
            }))
        };
        let layer = shadow::LayerDraw {
            target,
            index,
            renewed: sun.whole(cascade) && refracted.is_none_or(|sheet| sun.whole(sheet)),
            sheets: [
                sheet_draw(cascade)?,
                refracted.map(sheet_draw).transpose()?.flatten(),
            ],
        };
        let due = || layer.sheets.iter().flatten();
        // A pass that encodes no caster draw only clears its layer, and one whose layer holds what
        // it should is not begun. Tile-based GPUs write no trustworthy timestamp pair for either,
        // so it reserves none and the batch records it as cleared in its place.
        let contributes = due().any(|sheet| sheet.contribution.is_some());
        let synthetic = due().any(|sheet| {
            let culled = sheet.casters.culled.is_some();
            sheet
                .casters
                .draws
                .iter()
                .any(|draw| shadow::caster_command(draw, culled).is_some())
        });
        let draws = contributes || synthetic;
        let reserved = draws && self.timings.is_some();
        let timings = match self.timings.as_deref_mut() {
            Some(timings) if !draws => {
                timings.record_cleared_pass(self.generation, &pass.name, pass.timing)?;
                None
            }
            timings => timings,
        };
        if due().next().is_none() {
            return Ok(());
        }
        let shadow_owners = timings.as_ref().map(|_| {
            let live_contrib = contribution
                .filter(|_| contributes)
                .map(|entry| entry.pass_owners(crate::timing::ContributedPass::Shadow));
            crate::timing::ContributionOwners::resolve_fused_live(
                crate::timing::FusedPassRole::Shadow,
                synthetic,
                false,
                live_contrib.as_ref(),
            )
        });
        let contributed = shadow.encode_layer(
            self.encoder,
            prepared.history.read_group(),
            &layer,
            shadow::LayerPass {
                compiled: pass,
                resource: self
                    .graph_ids
                    .shadow
                    .as_ref()
                    .ok_or(RenderError::GraphPassMismatch)?,
                generation: self.generation,
                timings: timings.map(|timings| (timings, shadow_owners.as_ref())),
            },
        )?;
        // A contribution may cull a layer it overlaps; the pass then received no
        // draw, and its reserved pair is never read.
        if reserved
            && !synthetic
            && !contributed
            && let Some(timings) = self.timings.as_deref_mut()
        {
            timings.void_last_pass(self.generation, &pass.name)?;
        }
        Ok(())
    }
}
