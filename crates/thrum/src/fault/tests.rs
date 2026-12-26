//! What a rule says, and to whom.

use crate::prelude::*;

#[test]
fn a_rule_says_things_and_nobody_is_flooded() {
    #[expect(clippy::needless_pass_by_value, reason = "a rule owns its parameters")]
    fn speak(everybody: Query<'_, Entity>) {
        for one in &everybody {
            log!(one, "is number {one}");
        }
        for _ in 0..100 {
            log!("again");
        }
    }
    let scene = |scene: &mut Scene| {
        scene.on_enter(|mut entities: Entities<'_>| {
            for _ in 0..3 {
                entities.spawn(());
            }
        });
        scene.rules(speak);
    };
    let mut game = Game::new("Talk").scene(scene).test().unwrap();
    let ((), said) = super::said::kept(|| {
        game.step().unwrap();
        super::said::quietly(|| game.step().unwrap());
    });
    assert_eq!(said.len(), 3 + 24 + 1);
    let second = &said[1];
    assert_eq!(second.entity.as_deref(), Some("2"));
    assert_eq!(
        (second.text.as_str(), second.tick),
        ("is number 2", Some(1))
    );
    assert!(second.at.as_deref().unwrap().starts_with(file!()));
    assert!(second.rule.as_deref().unwrap().ends_with("::speak"));
    assert_eq!((said[27].text.as_str(), said[27].more), ("", 76));
}
