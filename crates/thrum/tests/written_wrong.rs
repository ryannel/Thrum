//! What the compiler says about a function a rule or a picture cannot run: the parameter at fault.

/// The errors a source is refused with, each as the compiler prints it.
fn errors(source: &str) -> Vec<String> {
    let output = crate::support::compile_fixture(
        &format!("use thrum::prelude::*;\n{source}\nfn main() {{}}\n"),
        &["--emit=metadata", "--error-format=json"],
    );
    assert!(!output.status.success(), "the source compiled");
    String::from_utf8(output.stderr)
        .expect("rustc returned UTF-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("rustc returned JSON"))
        .filter(|message: &serde_json::Value| message["level"] == "error")
        .filter(|message| {
            message["spans"]
                .as_array()
                .is_some_and(|spans| !spans.is_empty())
        })
        .map(|message| message["rendered"].as_str().expect("rendered").to_owned())
        .collect()
}

#[test]
fn a_function_of_a_picture_or_a_rule_names_the_parameter_it_cannot_take() {
    let source = "
#[derive(Phase)] enum Stage { Play }
#[derive(Component)] struct Ball;
#[derive(Resource)] struct Score(u32);
fn moves(_: Frame, _: PhaseMut<Stage>, _: Ui) {}
fn moves_on(_: Frame, _: Query<(&Ball, &mut Transform3d)>) {}
fn writes(_: ResMut<Score>) {}
fn draws(_: Tick, _: Draw2d) {}
fn fine(_: Tick) {}
fn shows(_: Query<&Pose3d>) {}
fn describe(scene: &mut Scene) {
    scene.each_frame(moves);
    scene.each_frame((|| {}, moves_on));
    scene.each_frame(writes);
    scene.rules((fine, draws));
    scene.rules(shows);
    scene.rules(draws.during(Stage::Play));
    scene.players().control(draws);
}";
    let errors = errors(source);
    let named = [
        "T0102: a frame function cannot take `thrum::PhaseMut<'_, Stage>`",
        "T0102: a frame function's query cannot ask for `&mut thrum::Transform3d`",
        "T0102: a frame function cannot take `thrum::ResMut<'_, Score>`",
        "T0102: a rule cannot take `thrum::Draw2d<'_>`",
        "`thrum::Pose3d` is not a component",
        "T0102: a rule cannot take `thrum::Draw2d<'_>`",
        "T0102: a rule cannot take `thrum::Draw2d<'_>`",
    ];
    assert_eq!(errors.len(), named.len(), "{}", errors.join("\\n"));
    for (error, named) in errors.iter().zip(named) {
        assert!(error.contains(named), "missing {named:?} in {error}");
    }
}

/// A picture is drawn between ticks, where a transform still stands at the last one.
#[test]
fn a_frame_function_that_reads_a_transform_is_pointed_to_the_pose() {
    let errors = errors(
        "
#[derive(Component)] struct Ball;
fn drawn(_: Query<(&Transform3d, &Ball)>) {}
fn maybe(_: Query<(Entity, Option<&Transform3d>)>) {}
fn flat(_: Single<&Transform2d, With<Ball>>) {}
fn fine(_: Query<(&Pose3d, &Ball), With<Transform3d>>) {}
fn describe(scene: &mut Scene) {
    scene.each_frame(drawn);
    scene.each_frame(maybe);
    scene.each_frame(flat);
    scene.each_frame(fine);
}",
    );
    let kinds = ["Transform3d", "Transform3d", "Transform2d"];
    assert_eq!(errors.len(), kinds.len(), "{}", errors.join("\n"));
    for (error, kind) in errors.iter().zip(kinds) {
        let named = format!("T0102: a frame function's query cannot ask for `&thrum::{kind}`");
        assert!(error.contains(&named), "{error}");
        assert!(error.contains("ask for `&Pose2d` or `&Pose3d`"), "{error}");
    }
}

#[test]
fn params_with_a_static_query_says_which_lifetime_to_write() {
    let errors = errors(
        "
#[derive(Component)] struct Deck;
#[derive(Params)] struct Decks<'t> { decks: Query<'t, &'static Deck> }
fn ride(_: Decks) {}
fn describe(scene: &mut Scene) { scene.rules(ride); }",
    );
    let [error] = &errors[..] else {
        panic!("{}", errors.join("\n"));
    };
    assert!(
        error.contains("write `'t` here in place of `'static`"),
        "{error}"
    );
}

/// A game's own word is the game's, wherever both it and the prelude are in scope.
#[test]
fn a_games_own_hit_is_not_the_preludes() {
    let output = crate::support::check_game(
        "mod rules { use thrum::prelude::*; #[derive(Event)] pub struct Hit; }
use thrum::prelude::*;
use rules::*;
fn struck(_: Hit) {}
fn main() { struck(Hit); let _: Result = Ok(()); }",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
