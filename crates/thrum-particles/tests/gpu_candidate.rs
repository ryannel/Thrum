thrum_test_support::macos_gpu_test! {
fn a_traced_attempt_and_its_maps_retry_preserve_the_submitted_spray() {
    use super::fixture::{Fixture,day,particle_member,same};
    use std::sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}};
    use thrum_render::{
        capabilities::{HardwareRequest,RayStructureSelection as Outcome},
        contribution::{ContributionCandidate,ContributionFrame,ContributionPasses,SceneContribution,SceneSurface},
        runtime::FrameError,
    };
    use thrum_test_support::{Profile,Restriction,wait};

    struct Witness {
        fail:Arc<AtomicBool>,
        attempts:Arc<Mutex<Vec<bool>>>,
    }
    impl SceneContribution for Witness {
        fn supports_candidate_preparation(&self)->bool{true}
        fn prepare_candidate(&self,surface:&SceneSurface<'_>)->Result<ContributionCandidate,FrameError>{
            self.attempts.lock().unwrap().push(surface.ray_demand);
            if self.fail.load(Ordering::Relaxed) && surface.ray_demand {
                // The particles are first in the list. Trigger a real validation
                // failure after their candidate is complete but before install.
                let module=surface.device.create_shader_module(wgpu::ShaderModuleDescriptor{
                    label:Some("particle fallback fault"),
                    source:wgpu::ShaderSource::Wgsl("@compute @workgroup_size(1) fn valid_entry() {}".into()),
                });
                let _pipeline=surface.device.compute(&wgpu::ComputePipelineDescriptor{
                    label:Some("intentional traced-only test fault"),layout:None,module:&module,
                    entry_point:Some("absent_entry"),cache:None,compilation_options:wgpu::PipelineCompilationOptions::default(),
                });
            }
            Ok(ContributionCandidate::new(self.passes(),self.effect_graph(),|_:&mut Self|{}))
        }
        fn rebuild(&mut self,surface:&SceneSurface<'_>)->Result<(),FrameError>{
            self.attempts.lock().unwrap().push(surface.ray_demand);
            Ok(())
        }
        fn passes(&self)->ContributionPasses{ContributionPasses::default()}
        fn encode_upload(&mut self,_:&mut wgpu::CommandEncoder,_:&ContributionFrame){}
    }

    let Some(gpu)=thrum_test_support::gpu("particle candidate",Some(wgpu::Backend::Metal)) else {return;};
    if !gpu.adapter.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY){
        thrum_test_support::skip("particle candidate","ray queries unavailable");
        return;
    }
    let request=HardwareRequest::parse("ray-query").unwrap();
    let (device,queue,caps)=gpu.device_with_hardware(Profile::Portable,&Restriction::default(),1,&request).unwrap();
    let caps=caps.with_recipe_override("apple-tile").unwrap();
    let mut reference=None;
    for (rays,fault) in [(false,false),(true,false),(true,true)] {
        let mut f=Fixture::new(&device,&queue,&caps,rays);
        let fail=Arc::new(AtomicBool::new(false));
        let attempts=Arc::new(Mutex::new(Vec::new()));
        let witness=Witness{fail:Arc::clone(&fail),attempts:Arc::clone(&attempts)};
        let status=f.attach(particle_member(true),Some(Box::new(witness)));
        let enabled=if rays {Outcome::Enabled} else {Outcome::NotRequested};
        assert_eq!(f.host.ray_structure_selection(),enabled);
        let initial=f.draw(0);
        let held=f.draw(12);
        assert_ne!(initial,held,"positive visible spray");
        let before=status.status();
        assert_eq!(before.accepted,12);
        attempts.lock().unwrap().clear();
        fail.store(fault,Ordering::Relaxed);
        let mut replacement=pollster::block_on(f.host.visual_prepare_inputs().prepare(day(),1.0,Some([17;32]))).unwrap();
        wait::until("visual publication", std::time::Duration::from_secs(12), || {
            f.device.poll(wgpu::PollType::Poll).unwrap();
            f.host.publish_visual(&mut replacement).unwrap().then_some(())
        });
        assert_eq!(status.status(),before,"candidate installation changed counts");
        let first=f.draw(12);
        let expected=if fault{Outcome::PreparationFailed}else{enabled};
        assert_eq!(f.host.ray_structure_selection(),expected);
        assert_eq!(status.status(),before,"the held tick was applied twice");
        same(&held,&first,"held births survived candidate preparation");
        if fault {
            assert_eq!(attempts.lock().unwrap().as_slice(),[true,false]);
        } else {
            assert_eq!(attempts.lock().unwrap().as_slice(),[rays]);
        }
        if let Some(bytes)=reference.as_deref() {
            same(bytes,&first,"the first image agrees with the Maps control");
        } else {reference=Some(first);}
    }
}
}
