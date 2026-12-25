//! GAME-UI WP7.1: a style on interface text, read from the test screen with no window.
//!
//! A game written against the public API has a status display, a button and a modal. On even ticks its
//! frame function gives a text each word of a style, a title one, and three texts a `ui.styled` block;
//! on odd ticks it describes the same texts with no style. A story line fades from a timer.

use thrum::prelude::*;
use thrum::{ShownText, TestGame};

const GOLD: Color = Color::rgb(1.0, 0.7, 0.2);
const VEIL: Color = Color::rgba(0.0, 0.0, 0.0, 0.5);
const INK: Color = Color::rgb(0.94, 0.97, 1.0);
const SURFACE: Color = Color::rgba(0.008, 0.015, 0.030, 0.90);

/// Whether the world's tick is even: the pictures this game styles.
fn even(tick: Tick) -> bool {
    (0..=400)
        .step_by(2)
        .any(|number| tick.number() == Tick::test(number).number())
}

#[derive(Resource)]
struct Run {
    wave: u32,
    health: u16,
    paused: bool,
}

#[derive(Resource)]
struct Story {
    shown: Timer,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn status(mut ui: Ui<'_>, run: Res<'_, Run>, frame: Frame, tick: Tick) {
    let styled = even(tick);
    ui.top_left(|ui| {
        ui.text(format!("Wave {}", run.wave));
        // A bar and a button inside a styled block keep their looks.
        let block = if styled {
            Style::new().color(GOLD).panel(Panel::None)
        } else {
            Style::new()
        };
        ui.styled(block, |ui| {
            ui.bar(f32::from(run.health) / 100.0);
            let _ = ui.button("Shop").clicked();
        });
        ui.time(frame.in_scene());
    });
    if run.paused {
        ui.modal("Paused", |ui| {
            let _ = ui.button("Resume").clicked();
        });
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn story(mut ui: Ui<'_>, story: Res<'_, Story>, frame: Frame, tick: Tick) {
    let styled = even(tick);
    // Described after the status display, so painted over it.
    ui.top_left(|ui| {
        let words = [
            ("coloured", Style::new().color(GOLD)),
            ("faint", Style::new().alpha(0.5)),
            ("centred", Style::new().align(Align::Center)),
            ("righted", Style::new().align(Align::Right)),
            ("large", Style::new().size(Size::Title)),
            ("1234", Style::new().tabular()),
            ("bare", Style::new().panel(Panel::None)),
            ("veiled", Style::new().panel(Panel::Color(VEIL))),
        ];
        for (line, style) in words {
            let view = ui.text(line);
            if styled {
                view.style(style);
            }
        }
        let title = ui.title("Chapter One");
        if styled {
            title.style(Style::new().color(GOLD));
        }
        let block = if styled {
            Style::new()
                .align(Align::Center)
                .panel(Panel::None)
                .alpha(0.75)
        } else {
            Style::new()
        };
        let body = |ui: &mut Ui<'_>| {
            ui.text("The tide came in.");
            ui.text("The lamps went out.");
            ui.text("Nobody slept.");
        };
        if styled {
            ui.styled(block, body);
        } else {
            body(ui);
        }
        ui.text("Wave 3 · Health 80");
    });
    ui.bottom_center(|ui| {
        ui.text("A story line").style(
            Style::new()
                .panel(Panel::None)
                .alpha(frame.fraction(&story.shown)),
        );
    });
}

/// The same game with no style anywhere.
fn plain_story(mut ui: Ui<'_>, frame: Frame) {
    ui.top_left(|ui| {
        for line in [
            "coloured", "faint", "centred", "righted", "large", "1234", "bare", "veiled",
        ] {
            ui.text(line);
        }
        ui.title("Chapter One");
        ui.text("The tide came in.");
        ui.text("The lamps went out.");
        ui.text("Nobody slept.");
        ui.text("Wave 3 · Health 80");
    });
    ui.bottom_center(|ui| {
        ui.text("A story line");
    });
    let _ = frame;
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn plain_status(mut ui: Ui<'_>, run: Res<'_, Run>, frame: Frame) {
    ui.top_left(|ui| {
        ui.text(format!("Wave {}", run.wave));
        ui.bar(f32::from(run.health) / 100.0);
        let _ = ui.button("Shop").clicked();
        ui.time(frame.in_scene());
    });
    if run.paused {
        ui.modal("Paused", |ui| {
            let _ = ui.button("Resume").clicked();
        });
    }
}

fn game(styled: bool) -> Result<TestGame> {
    Game::new("Styled text")
        .resource(Run {
            wave: 3,
            health: 80,
            paused: false,
        })
        .resource(Story {
            shown: Timer::after(Tick::test(0), seconds(1)),
        })
        .scene(move |scene: &mut Scene| {
            scene.rules(|mut run: ResMut<'_, Run>| {
                run.health = run.health.saturating_sub(1).max(10);
            });
            if styled {
                scene.each_frame(status);
                scene.each_frame(story);
            } else {
                scene.each_frame(plain_status);
                scene.each_frame(plain_story);
            }
        })
        .test()
}

fn unstyled(text: &str, title: bool) -> ShownText {
    ShownText {
        text: text.to_owned(),
        title,
        label: false,
        color: INK,
        alpha: 1.0,
        align: Align::Left,
        size: if title { Size::Title } else { Size::Text },
        tabular: true,
        panel: Panel::Color(SURFACE),
        painted: true,
        missing: 0,
    }
}

fn find<'a>(texts: &'a [ShownText], text: &str) -> &'a ShownText {
    texts
        .iter()
        .find(|shown| shown.text == text)
        .unwrap_or_else(|| panic!("{text:?} is not in the picture: {texts:#?}"))
}

#[test]
fn each_word_of_a_style_is_reported_for_its_text_and_title() -> Result {
    let mut game = game(true)?;
    let texts = game.screen().texts();
    println!("styled picture at tick 0:\n{texts:#?}");
    let styled = |text: &str, edit: fn(&mut ShownText)| {
        let mut shown = unstyled(text, false);
        shown.tabular = false;
        edit(&mut shown);
        shown
    };
    assert_eq!(
        *find(&texts, "coloured"),
        styled("coloured", |s| s.color = GOLD)
    );
    assert_eq!(*find(&texts, "faint"), styled("faint", |s| s.alpha = 0.5));
    assert_eq!(
        *find(&texts, "centred"),
        styled("centred", |s| s.align = Align::Center)
    );
    assert_eq!(
        *find(&texts, "righted"),
        styled("righted", |s| s.align = Align::Right)
    );
    assert_eq!(
        *find(&texts, "large"),
        styled("large", |s| s.size = Size::Title)
    );
    assert_eq!(*find(&texts, "1234"), styled("1234", |s| s.tabular = true));
    assert_eq!(
        *find(&texts, "bare"),
        styled("bare", |s| s.panel = Panel::None)
    );
    assert_eq!(
        *find(&texts, "veiled"),
        styled("veiled", |s| s.panel = Panel::Color(VEIL))
    );
    let mut title = unstyled("Chapter One", true);
    title.tabular = false;
    title.color = GOLD;
    assert_eq!(*find(&texts, "Chapter One"), title);
    for line in ["The tide came in.", "The lamps went out.", "Nobody slept."] {
        let mut shown = unstyled(line, false);
        shown.tabular = false;
        shown.align = Align::Center;
        shown.panel = Panel::None;
        shown.alpha = 0.75;
        assert_eq!(*find(&texts, line), shown);
    }
    Ok(())
}

#[test]
fn a_text_with_no_style_and_the_controls_report_what_they_did() -> Result {
    let mut game = game(true)?;
    game.set_resource(Run {
        wave: 3,
        health: 80,
        paused: true,
    })?;
    let styled = game.screen().texts();
    let styled_elements = game.screen().__interface_elements();
    // A text given no style, and the clock, in the styled picture.
    assert_eq!(*find(&styled, "Wave 3"), unstyled("Wave 3", false));
    assert_eq!(*find(&styled, "0:00"), unstyled("0:00", false));
    let mut plain = self::game(false)?;
    plain.set_resource(Run {
        wave: 3,
        health: 80,
        paused: true,
    })?;
    let unstyled_texts = plain.screen().texts();
    let unstyled_elements = plain.screen().__interface_elements();
    // The button's label, the bar and the modal are what they are in the game with no styles.
    for label in ["Shop", "Resume", "Paused"] {
        assert_eq!(
            find(&styled, label),
            find(&unstyled_texts, label),
            "{label}"
        );
    }
    let shop = find(&styled, "Shop");
    assert!(shop.label && shop.color == INK && shop.panel == Panel::Color(SURFACE));
    let controls = |elements: &[String]| -> Vec<String> {
        elements
            .iter()
            .filter(|element| !element.contains(" text "))
            .cloned()
            .collect()
    };
    println!(
        "controls, bars and the modal: {:#?}",
        controls(&styled_elements)
    );
    assert_eq!(controls(&styled_elements), controls(&unstyled_elements));
    assert!(
        styled_elements
            .iter()
            .any(|element| element.contains("TopLeft Bar(Bar { fraction: 0.8,"))
    );
    assert!(
        styled_elements
            .iter()
            .any(|element| element.starts_with("Modal") && element.contains("\"Resume\""))
    );
    // In the game with no styles, every text reports its place's look: centred in the middle
    // column and in a modal, at the left elsewhere.
    for shown in &unstyled_texts {
        if !shown.label {
            let mut plain = unstyled(&shown.text, shown.title);
            if ["Paused", "A story line"].contains(&shown.text.as_str()) {
                plain.align = Align::Center;
            }
            assert_eq!(*shown, plain, "{}", shown.text);
        }
    }
    Ok(())
}

#[test]
fn a_style_lasts_only_the_picture_that_described_it() -> Result {
    let mut game = game(true)?;
    assert_eq!(find(&game.screen().texts(), "coloured").color, GOLD);
    game.step()?;
    let next = game.screen().texts();
    for line in [
        "coloured",
        "faint",
        "centred",
        "large",
        "bare",
        "veiled",
        "The tide came in.",
    ] {
        assert_eq!(*find(&next, line), unstyled(line, false), "{line}");
    }
    assert_eq!(*find(&next, "Chapter One"), unstyled("Chapter One", true));
    game.step()?;
    assert_eq!(find(&game.screen().texts(), "coloured").color, GOLD);
    Ok(())
}

#[test]
fn a_line_fades_with_a_timer_and_adds_nothing_at_zero() -> Result {
    let mut game = game(true)?;
    let read =
        |game: &mut TestGame| -> ShownText { find(&game.screen().texts(), "A story line").clone() };
    // A picture samples the world's clock a tick behind its newest tick, so the picture after
    // tick 1 shows the timer's start, after tick 31 its middle and after tick 61 its end.
    // The timer runs one second, 60 ticks.
    game.step()?;
    let start = read(&mut game);
    game.step_ticks(30)?;
    let middle = read(&mut game);
    game.step_ticks(30)?;
    let end = read(&mut game);
    println!(
        "alpha at the start, middle and end: {} {} {}",
        start.alpha, middle.alpha, end.alpha
    );
    assert_eq!([start.alpha, middle.alpha, end.alpha], [0.0, 0.5, 1.0]);
    assert!(!start.painted, "a line at alpha 0 adds to the paint");
    assert!(middle.painted && end.painted);
    Ok(())
}

#[test]
fn a_text_described_later_is_painted_later_and_the_modal_last() -> Result {
    let mut game = game(true)?;
    game.set_resource(Run {
        wave: 3,
        health: 80,
        paused: true,
    })?;
    let texts = game.screen().texts();
    let order: Vec<&str> = texts.iter().map(|shown| shown.text.as_str()).collect();
    println!("paint order: {order:?}");
    let at = |text: &str| order.iter().position(|shown| *shown == text).expect(text);
    assert!(
        at("Wave 3") < at("coloured"),
        "the caption is painted under the status display"
    );
    assert!(at("0:00") < at("coloured"));
    assert!(at("Nobody slept.") < at("A story line"));
    assert_eq!(&order[order.len() - 2..], ["Paused", "Resume"]);
    Ok(())
}

#[test]
fn a_line_with_a_middle_dot_draws_every_glyph() -> Result {
    let mut game = game(true)?;
    let texts = game.screen().texts();
    assert_eq!(find(&texts, "Wave 3 · Health 80").missing, 0);
    for shown in &texts {
        assert_eq!(shown.missing, 0, "{}", shown.text);
    }
    Ok(())
}

#[test]
fn styles_leave_the_world_as_it_is() -> Result {
    let mut styled = game(true)?;
    let mut plain = game(false)?;
    for _ in 0..120 {
        for game in [&mut styled, &mut plain] {
            game.step()?;
            game.screen().advance(seconds(0.25))?;
        }
    }
    println!(
        "digests after 120 ticks: {:#x} {:#x}",
        styled.digest(),
        plain.digest()
    );
    assert_eq!(styled.digest(), plain.digest());
    Ok(())
}
