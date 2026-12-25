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
