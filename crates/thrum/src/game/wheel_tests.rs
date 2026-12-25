//! Which screens have a use for the wheel, and which leave it to the page around them.
use crate::prelude::*;

const SHOP: InputContext = InputContext::new("shop");

#[derive(LocalActions)]
struct View {
    #[bind(Mouse::wheel())]
    zoom: Zoom,
}

#[derive(LocalActions)]
#[context(SHOP)]
struct Shelves {
    #[bind(Mouse::WHEEL_DOWN)]
    next: Button,
    #[bind(Key::Escape)]
    leave: Button,
}

#[derive(LocalActions)]
struct Fingers {
    #[bind(Touch::pinch())]
    zoom: Zoom,
}

/// A page grows under a game that has no use for a pinch, and under no other.
#[test]
fn a_pinch_is_the_games_where_it_changes_a_zoom() -> Result {
    #[expect(clippy::needless_pass_by_value, reason = "frame functions do so too")]
    fn look<A: Zooms>(view: MyInput<'_, A>) {
        assert!(view.zoom().times() > 0);
    }
    trait Zooms: LocalActions + 'static {
        fn zoom(&self) -> Zoom;
    }
    impl Zooms for View {
        fn zoom(&self) -> Zoom {
            self.zoom
        }
    }
    impl Zooms for Fingers {
        fn zoom(&self) -> Zoom {
            self.zoom
        }
    }
    #[expect(clippy::needless_pass_by_value, reason = "frame functions do so too")]
    fn browse(shelves: MyInput<'_, Shelves>) {
        assert!(!shelves.next.held && !shelves.leave.held);
    }
    let mut wheel = Game::new("Wheel")
        .scene(|scene: &mut Scene| scene.each_frame(look::<View>))
        .test()?;
    let mut fingers = Game::new("Fingers")
        .scene(|scene: &mut Scene| scene.each_frame(look::<Fingers>))
        .test()?;
    for (takes, before, after) in [
        {
            let takes = wheel.screen.input.takes_pinch();
            let before = wheel.screen().zoom(View::ZOOM).times();
            wheel.screen().pinch(2.0);
            (takes, before, wheel.screen().zoom(View::ZOOM).times())
        },
        {
            let takes = fingers.screen.input.takes_pinch();
            let before = fingers.screen().zoom(Fingers::ZOOM).times();
            fingers.screen().pinch(2.0);
            (takes, before, fingers.screen().zoom(Fingers::ZOOM).times())
        },
    ] {
        assert!(takes);
        assert_eq!(after, before + before);
    }
    assert!(!fingers.screen.input.takes_wheel(), "nothing reads a wheel");
    let mut shop = Game::new("Shop")
        .scene(|scene: &mut Scene| scene.each_frame(browse))
        .test()?;
    shop.screen.input.context(SHOP);
    assert!(!shop.screen.input.takes_pinch());
    Ok(())
}

/// A page scrolls under a game that has no use for the wheel.
#[test]
fn the_wheel_is_the_games_where_an_action_reads_it() -> Result {
    #[expect(clippy::needless_pass_by_value, reason = "frame functions do so too")]
    fn look(view: MyInput<'_, View>) {
        assert!(view.zoom.times() > 0);
    }
    #[expect(clippy::needless_pass_by_value, reason = "frame functions do so too")]
    fn browse(shelves: MyInput<'_, Shelves>) {
        assert!(!shelves.next.held && !shelves.leave.held);
    }
    let takes = |scene: fn(&mut Scene), context| -> Result<bool> {
        let mut game = Game::new("Wheel").scene(scene).test()?;
        game.screen.input.context(context);
        Ok(game.screen.input.takes_wheel())
    };
    let view = |scene: &mut Scene| scene.each_frame(look);
    let shop = |scene: &mut Scene| scene.each_frame(browse);
    assert!(takes(view, InputContext::PLAY)?);
    assert!(takes(shop, SHOP)?);
    assert!(!takes(shop, InputContext::PLAY)?);
    assert!(!takes(|_| {}, InputContext::PLAY)?);
    Ok(())
}
