thrum_test_support::macos_gpu_test! {
fn submitted_births_repeat_across_a_hold_and_survive_discard_and_capture() {
    use super::fixture::{Fixture,particle_member,same};
    let Some(gpu)=thrum_test_support::gpu("particle display time",Some(wgpu::Backend::Metal)) else {return;};
    let mut f=Fixture::portable(&gpu);
    let status=f.attach(particle_member(true),None);
    let empty=f.draw(0);
    let first=f.draw(11);
    assert_eq!(status.status().accepted,11);
    assert_ne!(first,empty,"a positive visible control");
    let held=f.draw(11);
    same(&first,&held,"held endpoint");
    f.host.world_mut().phase=Some(0.33);
    let phase=f.draw(11);
    assert_ne!(phase,first,"display phase changes the placed drops");
    same(&phase,&f.draw(11),"same sub-tick display phase");
    f.host.world_mut().phase=None;
    f.discard(22);
    assert_eq!(status.status().accepted,11,"discard published a birth");
    f.host.capture_pixels().unwrap();
    assert_eq!(status.status().accepted,11,"capture published a birth");
    let after=f.draw(22);
    assert_eq!(status.status().accepted,22);
    same(&after,&f.draw(22),"discard followed by resubmission");
    let budget=format!("0/{}",thrum_particles::BUDGET);
    f.host.set_quality_knob(&budget,0).unwrap();
    let off=f.draw(23);
    assert_eq!(status.status().accepted,23,"drawing off must not suppress the source");
    f.host.set_quality_knob(&budget,100).unwrap();
    let on=f.draw(23);
    assert_ne!(on,off);
    same(&on,&f.draw(23),"re-upload after the disabled draw");
    f.discard(93);
    let detached=f.host.capture_pixels().unwrap();
    assert_eq!(status.status().accepted,23);
    assert_ne!(detached,on,"a later capture ages the existing births");
    let wrapped=f.draw(93);
    assert_ne!(wrapped,detached,"only a submitted advance can refill the window");
    same(&wrapped,&f.draw(93),"whole ring turnover");
    assert_eq!(status.status().full,0);
}
}

thrum_test_support::macos_gpu_test! {
fn a_new_device_has_both_pipelines_before_its_first_empty_frame() {
    use super::fixture::{Fixture,particle_member,same};
    let Some(gpu)=thrum_test_support::gpu("particle replacement",Some(wgpu::Backend::Metal)) else {return;};
    let mut f=Fixture::portable(&gpu);
    let status=f.attach(particle_member(true),None);
    let empty=f.draw(0);
    let live=f.draw(9);
    assert_ne!(live,empty);
    f.replace(&gpu);
    let ready=f.host.creation_checkpoint();
    assert_eq!(ready.generation,2);
    for pass in ["particle flight and light","particle coverage"] {
        assert_eq!(ready.named_pipelines.get(pass),Some(&1),"{pass}: {ready}");
    }
    let fresh=f.draw(9);
    assert_eq!(status.status().accepted,0);
    same(&empty,&fresh,"initial reset picture after replacement");
    assert_ne!(fresh,f.draw(18));
    assert_eq!(status.status().accepted,9);
    let played=f.host.creation_checkpoint();
    assert_eq!(played.violations,0);
    assert_eq!(ready.named_pipelines,played.named_pipelines);
}
}

thrum_test_support::macos_gpu_test! {
fn a_dispersing_puff_spreads_its_fading_coverage_over_the_growing_area() {
    use super::fixture::{Fixture,same};
    use glam::Vec3;
    use thrum_particles::{Emitter,Particles,Source,Spread};
    use thrum_render::extract::SourceTick;
    struct Pulse;
    impl Source for Pulse {
        fn births(&self,tick:SourceTick,out:&mut Emitter<'_>){
            if tick.tick==1 {
                let mut b=super::launch(1);
                b.position=Vec3::new(0.,1.5,0.);
                b.velocity=Vec3::ZERO;
                assert!(out.post(b));
            }
        }
    }
    let Some(gpu)=thrum_test_support::gpu("dispersing mist",Some(wgpu::Backend::Metal)) else {return;};
    let mut f=Fixture::portable(&gpu);
    let mut kind=super::kind(1);
    kind.lifetime=Spread::fixed(1.);
    kind.gravity=Spread::fixed(0.);
    kind.appearance.radius=[0.1875,0.5625];
    kind.appearance.opacity=[0.75,0.];
    kind.appearance.radius_spread=0.5;
    let scale=super::launch(1).particle(&kind,1,0,glam::Vec2::ZERO).unwrap().radius_scale;
    assert!((scale-1.).abs()>0.01);
    f.attach(Particles::new(&[kind],Pulse).unwrap(),None);
    let empty=f.draw(0);
    let expanded=f.draw(31);
    assert_ne!(expanded,empty);
    // Half the spray remains after half a second and the radius
    // has doubled. Four times the area means 1/8 the initial opacity.
    kind.appearance.radius=[0.375*scale;2];
    kind.appearance.radius_spread=0.;
    kind.appearance.opacity=[0.09375;2];
    let mut reference=Fixture::portable(&gpu);
    reference.attach(Particles::new(&[kind],Pulse).unwrap(),None);
    same(&empty,&reference.draw(0),"same clear background");
    same(&expanded,&reference.draw(31),"keep the remaining coverage during expansion");
}
}

thrum_test_support::macos_gpu_test! {
fn a_longer_shutter_spreads_the_same_drop_over_a_longer_trail() {
    use super::fixture::Fixture;
    use glam::Vec3;
    use thrum_particles::{Emitter,Particles,Source,Spread};
    use thrum_render::extract::SourceTick;
    struct Flash;
    impl Source for Flash {
        fn births(&self,tick:SourceTick,out:&mut Emitter<'_>){
            if tick.tick==1 {
                let mut b=super::launch(1);
                b.position=Vec3::new(0.,1.5,0.);
                b.velocity=Vec3::X*12.;
                assert!(out.post(b));
            }
        }
    }
    let Some(gpu)=thrum_test_support::gpu("drop shutter",Some(wgpu::Backend::Metal)) else {return;};
    let coverage=|stretch| {
        let mut f=Fixture::portable(&gpu);
        let mut kind=super::kind(1);
        kind.gravity=Spread::fixed(0.);
        kind.appearance.radius=[0.20;2];
        kind.appearance.opacity=[0.65;2];
        kind.appearance.stretch=stretch;
        f.attach(Particles::new(&[kind],Flash).unwrap(),None);
        let empty=f.draw(0);
        let shot=f.draw(1);
        let mut total=0u32;
        let mut peak=0u8;
        let mut pixels=0;
        for (a,b) in empty.as_chunks::<4>().0.iter().zip(shot.as_chunks::<4>().0) {
            let contrast=(0..3).map(|i|a[i].abs_diff(b[i])).max().unwrap();
            total+=u32::from(contrast);
            peak=peak.max(contrast);
            pixels+=u32::from(contrast>0);
        }
        (total,peak,pixels)
    };
    // Sweep three diameters. Integrated contrast should stay close
    // even after display mapping, with a much fainter centre.
    let still=coverage(0.);
    let trail=coverage(0.1);
    assert!(still.0>0 && trail.2>still.2*2,"{still:?} vs {trail:?}");
    assert!(trail.0*2>still.0 && trail.0*2<still.0*3,"{still:?} vs {trail:?}");
    assert!(u16::from(trail.1)*2<u16::from(still.1),"{still:?} vs {trail:?}");
}
}
