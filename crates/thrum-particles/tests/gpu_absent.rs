thrum_test_support::macos_gpu_test! {
fn a_shadowed_scene_without_a_kind_adds_no_work_or_visible_change() {
    use super::fixture::{Fixture,particle_member,same};
    use thrum_render::{runtime::CreationPhase,contribution::{SceneContribution,SceneContributions}};
    let Some(gpu)=thrum_test_support::gpu("no particle cost",Some(wgpu::Backend::Metal)) else {return;};
    let mut scene=Fixture::portable(&gpu);
    let bare=scene.draw(0);
    let reference=scene.draw(12);
    drop(scene);

    // Empty and nonempty lists both pass through the same general renderer
    // attachment path. Count only the extra objects the member would add.
    let mut control=Fixture::portable(&gpu);
    control.host.attach_scene_contribution(Box::new(SceneContributions::default())).unwrap();
    same(&bare,&control.draw(0),"control host");
    same(&reference,&control.draw(12),"control tick");
    let empty=control.host.creation_checkpoint();
    drop(control);
    let mut f=Fixture::portable(&gpu);
    let member=particle_member(false);
    assert_eq!(member.passes(),thrum_render::contribution::ContributionPasses::default());
    let graph=member.effect_graph();
    assert!(graph.resources.is_empty() && graph.after_opaque.is_empty() && !graph.late_sun_visibility);
    assert_eq!(member.quality_knobs(), vec![]);
    let report=f.attach(member,None);
    same(&bare,&f.draw(0),"empty attachment");
    same(&reference,&f.draw(12),"no births or shadows added");
    let absent=f.host.creation_checkpoint();
    assert_eq!(report.status(),thrum_particles::Status::default());
    assert_eq!(absent.violations,0);
    assert!(!absent.named_pipelines.is_empty());
    assert_eq!(absent.named_pipelines,empty.named_pipelines);
    for phase in [CreationPhase::Build,CreationPhase::Transition,CreationPhase::Play] {
        assert_eq!(absent.phase(phase),empty.phase(phase));
    }
}
}
