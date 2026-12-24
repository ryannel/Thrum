use super::{
    Canvas, Display, Draw, Element, Group, OutputMetrics, Placed, State, Type,
    layout::{Scene, place},
};
use crate::{
    Color, Panel, Size, Style, Theme,
    frame::ui::{Control, Place, Rank},
};

/// Every picture a game is likely played at, with the density of its display.
const PICTURES: [([u32; 2], f64); 8] = [
    ([640, 360], 1.0),
    ([960, 540], 1.0),
    ([1280, 720], 1.0),
    ([1920, 1080], 1.0),
    ([3456, 2234], 2.0),
    ([3840, 2160], 1.0),
    ([1170, 2532], 3.0),
    ([2532, 1170], 3.0),
];

fn line(text: &str) -> Element {
    Element::Text(text.into(), Rank::Text, None)
}

fn styled(text: &str, style: Style) -> Element {
    Element::Text(text.into(), Rank::Text, Some(style))
}

fn button(id: u64, label: &str, detail: Option<&str>) -> Element {
    Element::Control(Control {
        id,
        key: None,
        label: label.into(),
        detail: detail.map(Into::into),
        enabled: true,
        choice_key: None,
    })
}

fn group(place: Place, elements: Vec<Element>) -> Group {
    Group { place, elements }
}

fn placed(groups: &[Group], (extent, density): ([u32; 2], f64), theme: &Theme) -> Placed {
    let mut kind = Type::new(theme).expect("the SDK's font");
    place(
        &mut kind,
        &Scene {
            canvas: Canvas::new(extent, [0.0; 4], density, theme.scale),
            theme,
            groups,
            touch: None,
            held: &[State::Idle; 16],
        },
    )
}

fn plates(placed: &Placed) -> usize {
    let plate = |item: &&super::Item| matches!(item.draw, Draw::Plate(..));
    placed.items.iter().filter(plate).count()
}

#[test]
fn the_sdk_font_draws_the_set_the_test_screen_reports() {
    let face = Type::new(&Theme::new()).expect("the SDK's font");
    for character in (0..=0x2fff_u32).filter_map(char::from_u32) {
        if crate::frame::ui::drawn(character) {
            assert!(face.atlas.face(0).has(character), "{character:?}");
            assert!(face.atlas.face(1).has(character), "{character:?}");
        }
    }
    assert!(!crate::frame::ui::drawn('漢') && !face.atlas.face(0).has('漢'));
}

#[test]
fn no_text_of_a_full_screen_is_cut_at_any_size() {
    let sentence = "Every ember on the ridge has to be carried down before the tide comes in";
    let mut groups: Vec<_> = [
        Place::TopLeft,
        Place::TopCenter,
        Place::TopRight,
        Place::Left,
        Place::Center,
        Place::Right,
        Place::BottomLeft,
        Place::BottomCenter,
        Place::BottomRight,
    ]
    .into_iter()
    .map(|place| group(place, vec![line("Embers 3 of 12"), line(sentence)]))
    .collect();
    groups.push(group(
        Place::Modal,
        vec![
            Element::Text("Choose a reward".into(), Rank::Title, None),
            button(1, "Longer lantern", Some(sentence)),
            button(2, "A much quieter pair of boots for the ridge", None),
        ],
    ));
    for picture in PICTURES {
        let placed = placed(&groups, picture, &Theme::new());
        assert!(placed.cut.is_empty(), "{picture:?}: {:?}", placed.cut);
        let whole = placed.lines.iter().filter(|line| line.text == sentence);
        assert_eq!(whole.count(), 10, "{picture:?}");
    }
}

#[test]
fn text_that_cannot_fit_is_named_instead_of_vanishing() {
    let wall = "All work and no play. ".repeat(400);
    let placed = placed(
        &[group(Place::Center, vec![line(&wall)])],
        PICTURES[1],
        &Theme::new(),
    );
    assert_eq!(placed.cut, [wall]);
}

#[test]
fn a_short_hint_takes_one_line_and_a_long_one_keeps_a_measure() {
    for picture in PICTURES {
        let hint = [group(
            Place::BottomCenter,
            vec![line("Push the weight onto the plate to open the gate")],
        )];
        let set = placed(&hint, picture, &Theme::new());
        let line_height = f64::from(set.lines[0].pixels) * 1.5;
        assert!(set.lines[0].rect[3] < line_height, "{picture:?}");
        let story = "The tide came in over the lamps, ".repeat(6);
        let set = placed(
            &[group(Place::Center, vec![line(&story)])],
            picture,
            &Theme::new(),
        );
        let [_, _, wide, tall] = set.lines[0].rect;
        assert!(tall > 2.0 * line_height, "{picture:?}");
        assert!(wide <= 30.1 * f64::from(set.lines[0].pixels), "{picture:?}");
    }
}

#[test]
fn text_takes_the_same_share_of_a_laptop_and_a_television() {
    let share = |extent, density, size| {
        let title = [group(
            Place::Center,
            vec![styled("Go", Style::new().size(size))],
        )];
        let set = placed(&title, (extent, density), &Theme::new());
        f64::from(set.lines[0].pixels) / f64::from(extent[1])
    };
    for size in [Size::Text, Size::Title, Size::Banner, Size::Poster] {
        let laptop = share([1920, 1080], 1.0, size);
        let television = share([3840, 2160], 1.0, size);
        assert!((laptop - television).abs() < 0.001, "{size:?}");
    }
    assert!(share([1920, 1080], 1.0, Size::Poster) > 0.12);
}

#[test]
fn a_long_banner_is_set_smaller_before_it_wraps() {
    let banner = |text: &str| {
        let banner = Element::Text(text.into(), Rank::Banner, None);
        placed(
            &[group(Place::Center, vec![banner])],
            ([1170, 2532], 3.0),
            &Theme::new(),
        )
    };
    let [short, long] = ["Beacon lit", "The beacon is lit at last"].map(banner);
    assert!(long.lines[0].pixels < short.lines[0].pixels);
    let [x, _, wide, tall] = long.lines[0].rect;
    assert!(tall < 1.5 * f64::from(long.lines[0].pixels), "one line");
    assert!(x > 0.0 && x + wide < 1170.0);
}

#[test]
fn groups_in_neighbouring_places_do_not_overlap() {
    let long = "The gate at the end of the ridge is still shut";
    for picture in PICTURES {
        let groups: Vec<_> = [
            Place::TopLeft,
            Place::TopCenter,
            Place::TopRight,
            Place::BottomLeft,
            Place::BottomCenter,
            Place::BottomRight,
            // Two in one place stand one under the other.
            Place::TopLeft,
        ]
        .map(|place| group(place, vec![line(long)]))
        .into();
        let set = placed(&groups, picture, &Theme::new());
        for (index, a) in set.lines.iter().enumerate() {
            for b in &set.lines[index + 1..] {
                let apart = (0..2).any(|axis| {
                    a.rect[axis] + a.rect[axis + 2] <= b.rect[axis]
                        || b.rect[axis] + b.rect[axis + 2] <= a.rect[axis]
                });
                assert!(apart, "{picture:?}: {:?} and {:?}", a.place, b.place);
            }
        }
    }
}

#[test]
fn full_panels_down_one_side_do_not_cover_each_other() {
    let lines: Vec<_> = (0..11).map(|at| line(&format!("Ember {at}"))).collect();
    let groups =
        [Place::TopLeft, Place::Left, Place::BottomLeft].map(|at| group(at, lines.clone()));
    let one = placed(&groups[..1], ([1280, 720], 1.0), &Theme::new());
    let all = placed(&groups, ([1280, 720], 1.0), &Theme::new());
    let panels: Vec<_> = all
        .items
        .iter()
        .filter(|item| matches!(item.draw, Draw::Plate(..)))
        .map(|item| item.rect)
        .collect();
    assert_eq!(panels.len(), 3);
    for pair in panels.windows(2) {
        assert!(pair[0][1] + pair[0][3] <= pair[1][1], "{panels:?}");
    }
    assert!(all.lines[0].rect[3] < one.lines[0].rect[3]);
}

#[test]
fn a_panel_is_one_plate_when_a_group_agrees_and_none_where_it_is_bare() {
    let count = |elements| {
        placed(
            &[group(Place::BottomCenter, elements)],
            PICTURES[2],
            &Theme::new(),
        )
    };
    let bare = Style::new().panel(Panel::None);
    let veil = Style::new().panel(Panel::Color(Color::rgba(0.0, 0.0, 0.0, 0.5)));
    assert_eq!(plates(&count(vec![line("One"), line("Two")])), 1);
    assert_eq!(plates(&count(vec![styled("One", bare)])), 0);
    assert_eq!(plates(&count(vec![styled("One", veil), line("Two")])), 2);
    // A bar is a track and a fill, on a panel of its own beside a bare line.
    assert_eq!(
        plates(&count(vec![styled("One", bare), Element::Bar(0.5)])),
        3
    );
    // Faded to nothing, a line and its panel leave nothing behind.
    let faded = count(vec![styled("One", Style::new().alpha(0.0))]);
    assert!(faded.items.is_empty() && faded.lines.is_empty());
}

#[test]
fn a_theme_changes_every_plate_at_once() {
    let theme = Theme::new()
        .corner(0.0)
        .border(3.0, Color::RED)
        .panel(Color::WHITE);
    let menu = [group(
        Place::Modal,
        vec![line("Paused"), button(1, "Resume", None)],
    )];
    let set = placed(&menu, PICTURES[2], &theme);
    let plates: Vec<_> = set
        .over
        .iter()
        .filter_map(|item| match &item.draw {
            Draw::Plate(plate, _) => Some(*plate),
            _ => None,
        })
        .skip(1)
        .collect();
    assert_eq!(plates.len(), 2, "the panel and the button");
    for plate in plates {
        assert!(plate.radius == 0.0 && plate.border >= 3.0);
    }
}

#[test]
fn an_unchanged_description_is_not_laid_out_again() {
    let mut display = Display::new(&Theme::new()).expect("interface");
    let mut lists = |score: u32| {
        let groups = [group(Place::TopLeft, vec![line(&format!("Score {score}"))])];
        let list = display
            .paint([1280, 720], &groups, None, |_| {})
            .expect("paint");
        (list.rows, display.tree.as_ref().expect("tree").stats())
    };
    let (first, _) = lists(10);
    let (same, _) = lists(10);
    assert!(std::sync::Arc::ptr_eq(&first, &same));
    // Digits keep their width, so a counting score changes letters in the boxes it has.
    let (_, before) = lists(10);
    let (_, after) = lists(11);
    assert_eq!(after.layouts, before.layouts);
    assert_eq!(after.lists, before.lists + 1);
}

#[test]
fn a_disc_past_the_edge_of_the_picture_stays_round() {
    let mut display = Display::new(&Theme::new()).expect("interface");
    let overlay = crate::frame::touch::TouchOverlay {
        stick: None,
        buttons: vec![crate::frame::touch::TouchButtonDraw {
            label: "Jump",
            center: [10.0, 715.0],
            radius: 30.0,
            pressed: false,
        }],
    };
    let list = display
        .paint([1280, 720], &[], Some(overlay), |_| {})
        .expect("paint");
    assert_eq!(
        (list.rows[0].position, list.rows[0].scale),
        ([-20.0, 685.0], [60.0; 2])
    );
}

#[test]
fn a_font_that_is_not_one_is_refused_by_name() {
    let error = Type::new(&Theme::new().font(b"not a font"))
        .err()
        .expect("refused");
    assert_eq!(error.0, "Theme::font");
}

#[test]
fn reload_keeps_window_points_and_insets_even_after_a_ui_free_game() {
    let theme = Theme::new();
    let extent = [1600, 900];
    let output = Some(OutputMetrics {
        extent,
        density: 2.0,
        insets: [14.0, 3.0, 1.0, 2.0],
    });
    assert!(Display::for_reload(None, output).expect("no UI").is_none());
    let mut next = Display::for_reload(Some(&theme), output)
        .expect("reload")
        .expect("with UI");
    let points = ([800.0, 450.0], [14.0, 3.0, 1.0, 2.0]);
    assert_eq!(next.touch_metrics(extent), points);
    next.submitted_keys.insert(4, 25);
    next.open = true;
    next.activation = Some(4);
    next.clear_for_reload(&theme.corner(2.0));
    assert_eq!(next.touch_metrics(extent), points);
    assert!(!next.open);
    assert!(next.activation.is_none());
    assert!(next.submitted_keys.is_empty());
    assert!(next.last_viewport.is_none());
    let offscreen = Display::for_reload(Some(&theme), None)
        .expect("reload")
        .expect("with UI");
    assert_eq!(offscreen.touch_metrics(extent), ([1600.0, 900.0], [0.0; 4]));
}

mod touch {
    use super::super::{Contact, Display, Event};
    use super::OutputMetrics;
    use crate::{self as thrum, TestGame};
    use std::time::Duration;
    use thrum::prelude::*;

    #[derive(Actions)]
    struct Walk {
        #[bind(Key::Space, Touch::button("Jump"))]
        jump: Button,
        #[bind(Keys::WASD, Touch::stick())]
        step: Stick,
    }

    fn read(inputs: Inputs<'_, Walk>) {
        let _ = inputs.of(Player::FIRST).jump.pressed;
    }

    fn play(scene: &mut Scene) {
        scene.rules(read);
    }

    #[test]
    fn a_finger_works_what_is_drawn_under_it_at_every_density() {
        for density in [1.0, 2.0, 3.0] {
            let mut game = Game::new("Touch").scene(play).test().expect("game");
            let extent = if density < 1.5 {
                [844, 390]
            } else if density < 2.5 {
                [1688, 780]
            } else {
                [2532, 1170]
            };
            let mut display = Display::new(&Theme::new()).expect("interface");
            display.output(OutputMetrics {
                extent,
                density,
                insets: [0.0; 4],
            });
            let (viewport, insets) = display.touch_metrics(extent);
            game.screen().touch_viewport(viewport, insets);
            game.screen.input.touch.visible = true;
            let paint = |display: &mut Display, game: &TestGame| {
                let overlay = game.screen.input.touch.overlay();
                display.paint(extent, &[], overlay, |_| {}).expect("paint");
                display.submitted(Duration::ZERO);
            };
            paint(&mut display, &game);
            let middle = |display: &Display, item: usize| {
                let [x, y, wide, tall] = display.placed.items[item].rect;
                [x + wide / 2.0, y + tall / 2.0]
            };
            let press = |finger, at| Event::Press {
                contact: Contact::Touch(finger),
                position: Some(at),
                intent: None,
            };
            let jump = middle(&display, 0);
            display.route(press(1, jump), Duration::ZERO, &mut game);
            let thumb = [200.0 * density, 200.0 * density];
            display.route(press(2, thumb), Duration::ZERO, &mut game);
            paint(&mut display, &game);
            let stick = middle(&display, 0);
            assert!(
                (0..2).all(|axis| (stick[axis] - thumb[axis]).abs() <= 1.0),
                "density {density}: the stick is at {stick:?}, not {thumb:?}"
            );
            let pushed = [thumb[0] + 20.0 * density, thumb[1]];
            let push = Event::Move(Contact::Touch(2), pushed);
            display.route(push, Duration::ZERO, &mut game);
            let touch = game.screen.input.touch.overlay().expect("controls");
            assert!(touch.buttons[0].pressed, "density {density}: the button");
            assert_eq!(touch.stick.expect("the stick").knob, [20.0, 0.0]);
        }
    }
}
