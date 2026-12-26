// The game that `thrum view` shows a model in: a sheet of pictures, and a window to turn it in.
//
// `rules.rs` is what stands in the world, `subject.rs` reads what the command says of the model in
// `told.txt` or `told.rs`, and `stage.rs` is the window.

mod rules;
mod stage;
mod subject;
mod told;

use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use rules::Now;
use subject::Subject;
use thrum::prelude::*;

/// What the command says of the model, in a file above the program. A page has no files and shows
/// what was compiled in, and so does a program that stands alone.
fn told() -> Option<(PathBuf, SystemTime)> {
    let program = std::env::current_exe().ok()?;
    let mut files = program.ancestors().map(|folder| folder.join("told.txt"));
    let file = files.find(|file| file.is_file())?;
    let written = fs::metadata(&file).and_then(|file| file.modified()).ok()?;
    Some((file, written))
}

/// The model as it was last told. A save of its file is read here before the next picture.
fn subject() -> &'static Subject {
    static SUBJECT: Mutex<Option<(Option<SystemTime>, &Subject)>> = Mutex::new(None);
    let mut last = SUBJECT.lock().unwrap_or_else(PoisonError::into_inner);
    let told = told();
    let written = told.as_ref().map(|(_, written)| *written);
    if let Some((read, subject)) = *last
        && read == written
    {
        return subject;
    }
    let text = told.and_then(|(file, _)| fs::read_to_string(file).ok());
    let text = text.unwrap_or_else(|| told::TOLD.to_owned());
    // As long as the program, for the few saves of a sitting.
    let subject = Box::leak(Box::new(Subject::read(&text)));
    *last = Some((written, subject));
    subject
}

pub fn game() -> Game {
    game_of(subject())
}

fn game_of(subject: &Subject) -> Game {
    let sheet = !subject.pages.is_empty();
    let game = Game::new("Thrum view")
        .add(rules_module!(crate::rules))
        .resource(subject.sheet.clone());
    if sheet {
        game.scene((rules::sheet, page))
    } else {
        game.scene((rules::stage, stage::screen))
    }
}

fn page(scene: &mut Scene) {
    scene.sky(Sky::clear().land(Color::hex(0x77746c)));
    scene.ground(Ground::flat().material(GROUND));
    scene.camera(Camera3d::default());
    if !subject().sheet.rows.is_empty() {
        // The first picture has the model, and none waits for it.
        let sheet = &subject().sheet;
        let solid = |moves| {
            let shows = |row: &&rules::Row| matches!(row.what, rules::What::Solid { moves: own, .. } if own == moves);
            sheet.rows.iter().any(|row| shows(&row))
        };
        let shapes = [(solid(false), sheet.stands), (solid(true), sheet.moves)];
        let shapes = shapes.iter().filter(|(shows, _)| *shows);
        scene.models(std::iter::once(sheet.model).chain(shapes.map(|(_, own)| *own)));
    }
    scene.each_frame(show_page);
}

// This program draws models. A game says so in its `art.rs`, which names them; here a model is
// found when the program runs.
thrum::__models!();

const GROUND: Color = Color::hex(0x77746c);
/// What a model of plain clay is painted in.
const CLAY: Color = Color::hex(0xb7b0a4);

fn show_page(
    now: Res<Now>,
    models: Query<Entity, With<rules::Subject>>,
    mut shown: Shown<Model>,
    mut camera: Screen<Camera3d>,
    mut sky: Screen<Sky>,
    mut last: Screen<LastPage>,
) {
    let Some(page) = now.page.and_then(|page| subject().pages.get(page as usize)) else {
        return;
    };
    if last.0 != now.page {
        last.0 = now.page;
        *camera = Camera3d::looking_at(page.eye, page.target).fov(page.fov);
        camera.near = 0.02;
        camera.cut();
        let [height, bearing] = page.sun;
        *sky = Sky {
            moon: page.moon,
            ..Sky::clear().sun(height, bearing)
        }
        .land(GROUND);
    }
    if page.clay {
        for model in &models {
            shown.of(model).material(CLAY);
        }
    }
}

/// The picture that this screen showed last.
#[derive(Default)]
struct LastPage(Option<u32>);

#[cfg(test)]
mod tests {
    use super::{game_of, rules, subject::Subject};
    use thrum::prelude::*;

    const SHEET: &str = "model fox\nticks 40\nbox -0.2 0 -0.4 0.2 0.5 0.4\nstand 180 0 0 0\nclip 0.8 Run\\nfast \\\\n\n\
        panel 0 1 3 0 0.2 0 30 40 120 1 0\ncopy 0 0 0 180 -1 0\nperson 1 0 0\n\
        panel 0 1 3 0 0.2 0 30 -40 120 0.1 1\ncopy -1 0 0 180 0 0.2\ncopy 1 0 0 180 0 0.6\n\
        rule 0 0 0 0.1 5\nlamp 1 1 1 6 800\n";

    #[test]
    fn a_sheet_shows_one_picture_after_the_other() -> Result {
        let told = Subject::read(SHEET);
        assert_eq!((told.clips[0].0, told.pages.len()), ("Run\nfast \\n", 2));
        let mut game = game_of(&told).test()?;
        let counted = |game: &mut thrum::TestGame, ticks| -> Result<[usize; 2]> {
            game.step_ticks(ticks)?;
            let all = game.find::<With<rules::Shown>>().len();
            Ok([game.find::<With<rules::Subject>>().len(), all])
        };
        // The model and the six parts of a person.
        assert_eq!(counted(&mut game, 8)?, [1, 7]);
        assert_eq!(counted(&mut game, 32)?, [1, 7]);
        // Two of it, a lamp and a rule of five stripes.
        assert_eq!(counted(&mut game, 8)?, [2, 8]);
        Ok(())
    }

    #[test]
    fn the_window_stands_the_model_beside_somebody() -> Result {
        let told = Subject::read(SHEET.split("panel").next().unwrap_or_default());
        let mut game = game_of(&told).test()?;
        game.step()?;
        assert_eq!(game.find::<With<rules::Whole>>().len(), 1);
        assert_eq!(game.find::<With<rules::Beside>>().len(), 6);
        Ok(())
    }
}
