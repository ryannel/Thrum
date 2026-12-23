//! A ring of stones that starts the way a scene with data of its own does. In Chrome it is opened
//! by its own `create_game_scene`, which fetches where the stones stand before the first picture
//! and the Sun's later bearings after it. On the Mac, `./dev scene examples/release-page` opens the
//! same ring from the same file.

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    thrum_app::sky::run(
        thrum_app::Config::new("release-page-scene", "Ring of stones"),
        || scene::build(include_str!("../data/stones.txt"), std::rc::Rc::default()),
    );
}

mod scene {
    use std::{cell::Cell, rc::Rc};
    use thrum_app::sky::{
        Camera, Controls, CookedMaterial, Display, Look, MeshPlacement, SkyBuildError, SkyGame,
    };

    /// Build the ring from its data file. The Sun turns towards `bearing` once one arrives.
    pub(crate) fn build(
        stones: &str,
        bearing: Rc<Cell<Option<f32>>>,
    ) -> Result<SkyGame, SkyBuildError> {
        let stones = stones
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(stone)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| SkyBuildError::Scene("stones.txt needs four numbers a line".into()))?;
        let mut controls = Controls::new();
        let elevation = controls
            .slider("sun.elevation", "Sun height", 2.0..=50.0)
            .default(16.0)
            .step(0.5)
            .display(Display::plain(1, "°"))
            .add()?;
        let mut azimuth = 160.0;
        let camera = Camera::look_at([0.0, 1.7, 15.0], [0.0, 1.5, 0.0], 40.0);
        SkyGame::new(controls, camera, move |controls, sky| {
            if let Some(bearing) = bearing.get() {
                azimuth += (bearing - azimuth) * 0.02;
            }
            sky.sun_elevation_degrees = controls.get(elevation);
            sky.sun_azimuth_degrees = azimuth;
        })
        .with_look(Look::reference())
        .with_meshes(stones)
        .map_err(Into::into)
    }

    fn stone(line: &str) -> Option<MeshPlacement> {
        let mut numbers = line.split_whitespace().map(str::parse::<f32>);
        let mut next = || numbers.next()?.ok();
        let (east, north, turn, size) = (next()?, next()?, next()?, next()?);
        Some(
            MeshPlacement::new("meshes/rock", "textures/white")
                .on_ground()
                .material(CookedMaterial {
                    base_colour: [0.42, 0.40, 0.36, 1.0],
                    roughness: 0.9,
                    metalness: 0.0,
                })
                .rotate_degrees([0.0, 0.0, 1.0], -90.0)
                .yaw_degrees(turn)
                .scale(size)
                .at([east, 0.0, -north]),
        )
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::{cell::Cell, rc::Rc};

    use thrum_app::{
        sky::{SkyGame, use_store},
        web::{ControlTiming, PageGame, PageRuntime, read_exported_store},
    };
    use thrum_asset::{AssetError, BrowserFetch, Fetch};
    use wasm_bindgen::prelude::*;
    use web_sys::HtmlCanvasElement;

    /// Later files, asked for one after another once the first picture is up.
    const LATER: [&str; 2] = ["light/first.txt", "light/second.txt"];

    #[wasm_bindgen]
    pub(crate) struct RingScene {
        page: PageGame<SkyGame>,
        files: String,
        asked: bool,
        bearing: Rc<Cell<Option<f32>>>,
    }

    /// Fetch the scene's data and its store, then prepare it on the canvas.
    #[wasm_bindgen]
    #[expect(unreachable_pub, reason = "wasm-bindgen exports public functions only")]
    pub async fn create_game_scene(
        canvas: HtmlCanvasElement,
        store: String,
        files: String,
    ) -> Result<RingScene, JsValue> {
        let stones = text(&format!("{files}stones.txt")).await.map_err(js)?;
        use_store(read_exported_store(&store).await.map_err(js)?);
        let bearing = Rc::default();
        let game = super::scene::build(&stones, Rc::clone(&bearing)).map_err(js)?;
        let page = PageGame::new(canvas, 1, game, ControlTiming::FrameSnapshot)
            .await
            .map_err(js)?;
        Ok(RingScene {
            page,
            files,
            asked: false,
            bearing,
        })
    }

    impl RingScene {
        fn page_runtime(&self) -> &dyn PageRuntime {
            &self.page
        }

        fn page_runtime_mut(&mut self) -> &mut dyn PageRuntime {
            if !self.asked && matches!(self.page.first_picture(), Ok(true)) {
                self.asked = true;
                wasm_bindgen_futures::spawn_local(follow(
                    self.files.clone(),
                    Rc::clone(&self.bearing),
                ));
            }
            &mut self.page
        }
    }

    thrum_app::export_page_methods!(RingScene);

    /// A later file that doesn't arrive leaves the Sun where it is.
    async fn follow(files: String, bearing: Rc<Cell<Option<f32>>>) {
        for name in LATER {
            if let Ok(text) = text(&format!("{files}{name}")).await
                && let Ok(degrees) = text.trim().parse()
            {
                bearing.set(Some(degrees));
            }
        }
    }

    async fn text(url: &str) -> Result<String, AssetError> {
        let reply = BrowserFetch.get(url).await?;
        if reply.status != 200 {
            return Err(AssetError::Status(reply.status));
        }
        Ok(String::from_utf8_lossy(&reply.body).into_owned())
    }

    fn js(error: impl std::fmt::Display) -> JsValue {
        JsValue::from_str(&error.to_string())
    }
}
