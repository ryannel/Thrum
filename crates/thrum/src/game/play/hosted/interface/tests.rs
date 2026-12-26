use super::{
    Canvas, Display, Draw, Element, Group, Held, Identity, OutputMetrics, Placed, State, Type,
    art::Art,
    layout::{Scene, place},
};
use crate::{
    Color, Device, Panel, Size, Style, Theme,
    frame::{
        touch::{TouchButtonDraw, TouchOverlay},
        ui::{Bar, Control, Glyph, Place, Prompt, Rank, Works},
    },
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
        icon: None,
        enabled: true,
        choice_key: None,
        works: Works::Press,
    })
}

fn group(place: Place, elements: Vec<Element>) -> Group {
    Group {
        elements,
        ..Group::new(place)
    }
}

fn placed(groups: &[Group], (extent, density): ([u32; 2], f64), theme: &Theme) -> Placed {
    placed_with(&Art::default(), groups, (extent, density), theme)
}

fn placed_with(
    art: &Art,
    groups: &[Group],
    (extent, density): ([u32; 2], f64),
    theme: &Theme,
) -> Placed {
    let mut kind = Type::new(theme).expect("the SDK's font");
    place(
        &mut kind,
        &Scene {
            canvas: Canvas::new(extent, [0.0; 4], density, theme.scale),
            theme,
            groups: &groups.iter().collect::<Vec<_>>(),
            touch: None,
            art,
            held: &[Held::of(State::Idle); 64],
            scrolled: &std::collections::HashMap::new(),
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
    assert_eq!(placed.cut.len(), 1);
    assert_eq!(placed.cut[0].text, wall);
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
fn a_hotbar_steps_aside_for_a_thumbs_buttons_before_it_climbs_over_the_hero() {
    let (extent, density) = ([2532, 1170], 3.0);
    let theme = Theme::new();
    let groups = [group(
        Place::BottomCenter,
        vec![line("Hold to climb, let go to fall")],
    )];
    let panel = |buttons: Vec<TouchButtonDraw>| {
        let overlay = TouchOverlay {
            stick: None,
            buttons,
        };
        let mut kind = Type::new(&theme).expect("the SDK's font");
        let placed = place(
            &mut kind,
            &Scene {
                canvas: Canvas::new(extent, [0.0; 4], density, theme.scale),
                theme: &theme,
                groups: &groups.iter().collect::<Vec<_>>(),
                touch: Some(&overlay),
                art: &Art::default(),
                held: &[Held::of(State::Idle); 64],
                scrolled: &std::collections::HashMap::new(),
            },
        );
        let mut items = placed.items.iter();
        let panel = items.find(|item| matches!(item.key, Identity::Panel(..)));
        panel.expect("a panel").rect
    };
    let button = |x: f64, y: f64| TouchButtonDraw {
        label: "Jump",
        #[expect(clippy::cast_possible_truncation, reason = "a place on a phone")]
        center: [(x / density) as f32, (y / density) as f32],
        radius: 34.0,
        pressed: false,
    };
    let [x, y, wide, high] = panel(Vec::new());
    let middle = y + high / 2.0;
    let near = panel(vec![button(x + wide + 40.0, middle)]);
    assert!(near[0] < x && near[1].to_bits() == y.to_bits(), "{near:?}");
    let under = panel(vec![button(x + wide / 2.0, middle)]);
    assert!(
        under[0].to_bits() == x.to_bits() && under[1] < y,
        "{under:?}"
    );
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
        plates(&count(vec![
            styled("One", bare),
            Element::Bar(Bar::new(0.5))
        ])),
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
        let list = display.paint([1280, 720], &groups, None, |_| {});
        (list.rows, [display.layouts, display.lists])
    };
    let (first, _) = lists(10);
    let (same, _) = lists(10);
    assert!(std::sync::Arc::ptr_eq(&first, &same));
    let (_, before) = lists(10);
    assert_eq!(before, [1, 1]);
    let (_, after) = lists(11);
    assert_eq!(after, [2, 2]);
}

#[test]
fn a_disc_past_the_edge_of_the_picture_stays_round() {
    let mut display = Display::new(&Theme::new()).expect("interface");
    let overlay = TouchOverlay {
        stick: None,
        buttons: vec![TouchButtonDraw {
            label: "Jump",
            center: [10.0, 715.0],
            radius: 30.0,
            pressed: false,
        }],
    };
    let list = display.paint([1280, 720], &[], Some(&overlay), |_| {});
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

/// Every pair of a text and a later one of another group whose boxes meet, by position in the list.
fn covering(placed: &Placed) -> Vec<(usize, usize)> {
    let meet = |a: [f64; 4], b: [f64; 4]| {
        (0..2).all(|axis| a[axis] < b[axis] + b[axis + 2] && b[axis] < a[axis] + a[axis + 2])
    };
    let lines = &placed.lines;
    (0..lines.len())
        .flat_map(|a| (a + 1..lines.len()).map(move |b| (a, b)))
        .filter(|&(a, b)| lines[a].place != lines[b].place && meet(lines[a].rect, lines[b].rect))
        .collect()
}

#[test]
fn a_sentence_in_each_place_of_a_row_stands_clear_of_the_others() {
    let sentence =
        "The tide is coming in over the lamps, so carry every ember up the ridge tonight";
    for picture in PICTURES {
        for row in [
            [Place::TopLeft, Place::TopCenter, Place::TopRight],
            [Place::Left, Place::Center, Place::Right],
            [Place::BottomLeft, Place::BottomCenter, Place::BottomRight],
        ] {
            let set = placed(
                &row.map(|place| group(place, vec![line(sentence)])),
                picture,
                &Theme::new(),
            );
            assert_eq!(covering(&set), [], "{picture:?} {row:?}");
            assert!(set.cut.is_empty(), "{picture:?} {row:?}");
            // None of it had to be set smaller for that.
            let alone = placed(
                &[group(row[0], vec![line(sentence)])],
                picture,
                &Theme::new(),
            );
            assert_eq!(set.lines[0].pixels, alone.lines[0].pixels, "{picture:?}");
        }
    }
}

/// Whether a line can be seen where its column is scrolled to.
fn in_sight(placed: &Placed, line: &super::layout::Line) -> bool {
    let [_, y, _, high] = line.rect;
    !line.scrolls
        || placed.bands.iter().any(|band| {
            let [_, top, _, tall] = band.view;
            band.key.0 == line.place && y >= top - 1.0 && y + high <= top + tall + 1.0
        })
}

#[test]
fn long_lists_have_a_part_of_the_picture_each_and_scroll_in_it() {
    let columns = [
        [Place::TopLeft, Place::Left, Place::BottomLeft],
        [Place::TopCenter, Place::Center, Place::BottomCenter],
        [Place::Left, Place::Center, Place::Right],
    ];
    let mut scrolled = 0;
    for picture in PICTURES {
        for (column, count) in columns
            .iter()
            .flat_map(|at| [10, 18, 60].map(|count| (at, count)))
        {
            let lines: Vec<_> = (0..count)
                .map(|at| line(&format!("Line {at} of this panel")))
                .collect();
            let groups = column.map(|place| group(place, lines.clone()));
            let set = placed(&groups, picture, &Theme::new());
            for (under, over) in covering(&set) {
                let both = in_sight(&set, &set.lines[under]) && in_sight(&set, &set.lines[over]);
                assert!(!both, "{picture:?} {column:?} {count}");
            }
            // Nobody brings these into sight with a pad, so their maker hears of them.
            for line in &set.lines {
                assert_eq!(set.cut.contains(line), !in_sight(&set, line), "{line:?}");
            }
            scrolled += set.bands.len();
        }
    }
    assert!(scrolled > 0, "no case is crowded enough to prove anything");
}

#[test]
fn a_menu_too_long_for_a_phone_keeps_its_size_and_its_title() {
    let theme = Theme::new();
    let menu = |count: u64| {
        let mut menu = vec![Element::Text("Settings".into(), Rank::Title, None)];
        menu.extend((0..count).map(|at| button(at, &format!("Option {at}"), None)));
        [group(Place::Modal, menu)]
    };
    let phone = ([2532, 1170], 3.0);
    let short = placed(&menu(3), phone, &theme);
    let long = placed(&menu(14), phone, &theme);
    let cut = Display::cut_text(&theme, phone, &menu(14), None).expect("the check");
    assert_eq!(cut, Vec::<String>::new());
    assert!(short.bands.is_empty() && long.bands.len() == 1);
    let size = |placed: &Placed, text: &str| {
        let line = placed.lines.iter().find(|line| line.text == text);
        line.expect("the line").pixels
    };
    assert_eq!(size(&short, "Option 1"), size(&long, "Option 1"));
    assert_eq!(size(&short, "Settings"), size(&long, "Settings"));
    let title = &long.lines[0];
    assert!(title.rect[1] > 0.0 && title.rect[1] + title.rect[3] <= long.bands[0].view[1]);
}

/// A page of the options with this many actions, each with every cap an action can have.
fn page(actions: u64) -> Group {
    let cap = |label: &str, device| Prompt {
        label: label.into(),
        device,
        glyph: Glyph::Pad,
        caption: None,
    };
    let control = |id, label: &str, works| {
        let Element::Control(control) = button(id, label, None) else {
            unreachable!("a button is a control")
        };
        Element::Control(Control { works, ..control })
    };
    let names = ["Sound", "Controls", "Accessibility"].map(str::to_owned);
    let mut elements = vec![
        Element::Text("Options".into(), Rank::Title, None),
        control(1, "", Works::Tabs(names.to_vec(), 1)),
    ];
    let caps = ["WASD", "\u{2190}\u{2191}\u{2193}\u{2192}"].map(|keys| cap(keys, Device::Keys));
    let caps = [caps.to_vec(), vec![cap("Left stick", Device::Pad)]].concat();
    elements.extend((0..actions).map(|at| {
        let works = Works::Binding(caps.clone(), None);
        control(10 + at, "Walk around", works)
    }));
    let foot = elements.len();
    elements.extend([
        button(2, "Reset to defaults", None),
        button(3, "Back", None),
    ]);
    Group {
        foot: Some(foot),
        menu: true,
        turns: Some(["LB", "RB"].map(|label| cap(label, Device::Pad))),
        ..group(Place::Modal, elements)
    }
}

#[test]
fn every_page_of_a_menu_stands_in_one_frame_with_its_caps_in_their_rows() {
    for picture in PICTURES {
        let rect = |placed: &Placed, of: Identity| {
            let mut items = placed.over.iter();
            let item = items.find(|item| item.key == of);
            item.unwrap_or_else(|| panic!("{of:?} in {picture:?}")).rect
        };
        let [short, long] = [1, 9].map(|rows| placed(&[page(rows)], picture, &Theme::new()));
        for part in [
            Identity::Panel(0, 0),
            Identity::Control(1, 0),
            Identity::Control(3, 0),
        ] {
            assert_eq!(
                rect(&short, part),
                rect(&long, part),
                "{part:?} in {picture:?}"
            );
        }
        let [left, top, wide, high] = rect(&short, Identity::Control(10, 0));
        for item in &short.over {
            if matches!(item.key, Identity::Control(10, _)) {
                let [x, y, w, h] = item.rect;
                assert!(
                    x >= left && y >= top && x + w <= left + wide && y + h <= top + high,
                    "{:?} of {picture:?} leaves its row",
                    item.rect
                );
            }
        }
    }
}

#[test]
fn text_past_the_safe_area_or_the_last_row_is_named() {
    let theme = Theme::new();
    let mut kind = Type::new(&theme).expect("the SDK's font");
    let mut cut = |extent, insets, scale, groups: &[Group]| {
        let scene = Scene {
            canvas: Canvas::new(extent, insets, 1.0, scale),
            theme: &theme,
            groups: &groups.iter().collect::<Vec<_>>(),
            touch: None,
            art: &Art::default(),
            held: &[],
            scrolled: &std::collections::HashMap::new(),
        };
        place(&mut kind, &scene).cut
    };
    // It would just reach under the notch and the home bar.
    let wall = [group(
        Place::Center,
        vec![line(&"All work and no play. ".repeat(100))],
    )];
    assert_eq!(cut([960, 540], [0.0; 4], 1.0, &wall).len(), 0);
    assert_eq!(
        cut([960, 540], [0.0, 100.0, 0.0, 100.0], 1.0, &wall).len(),
        1
    );
    // Three walls of bare small text are more letters than one interface draws.
    let small = Style::new().size(Size::Small).panel(Panel::None);
    let wall = "the quick brown fox jumps over ".repeat(150);
    let walls = [Place::TopLeft, Place::TopCenter, Place::TopRight]
        .map(|at| group(at, vec![styled(&wall, small)]));
    let over = cut([3840, 2160], [0.0; 4], 0.6, &walls);
    assert_eq!(over.len(), 1);
}

#[test]
fn a_running_clock_in_a_cut_text_is_said_once() {
    let mut display = Display::new(&Theme::new()).expect("interface");
    let wall = "All work and no play. ".repeat(150);
    for hundredths in [998, 999, 1000] {
        let clock = format!("{}.{:02} {wall}", hundredths / 100, hundredths % 100);
        let groups = [group(Place::Center, vec![line(&clock)])];
        display.paint([960, 540], &groups, None, |_| {});
    }
    assert_eq!(display.said.len(), 1);
    let said = display.said.iter().next().expect("one");
    assert!(said.1.chars().count() < 60, "{said:?}");
}

mod arriving;
mod boxes;
mod crowd;
mod reach;
mod writing;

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

    #[expect(
        clippy::needless_pass_by_value,
        reason = "rules take their parameters by value"
    )]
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
                display.paint(extent, &[], overlay.as_ref(), |_| {});
                display.submitted(&mut game.screen.interface.borrow_mut(), Duration::ZERO);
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
