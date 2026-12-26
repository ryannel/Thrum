//! What a model is and what is wrong with it, in words.

use std::fmt::{self, Write as _};

use thrum_cook::{Appraisal, BodyPart, Brought, Picture, Solidity, Wears};

/// The report on the model `name`.
pub(crate) fn report(name: &str, model: &Appraisal) -> Result<String, fmt::Error> {
    let mut text = String::new();
    let size: [f32; 3] = std::array::from_fn(|axis| model.high[axis] - model.low[axis]);
    writeln!(
        text,
        "{name}: {} high, {} wide and {} deep.{}",
        length(size[1]),
        length(size[0]),
        length(size[2]),
        match &model.level {
            Some(_) => String::new(),
            None => format!(" {}", facing(model)),
        }
    )?;
    writeln!(
        text,
        "{}, {}, {}, {}, {}.",
        count(model.triangles, "triangle"),
        count(model.draws, "draw"),
        count(model.materials.len(), "material"),
        count(model.bones, "bone"),
        count(model.clips.len(), "clip"),
    )?;
    if !model.materials.is_empty() {
        writeln!(text, "\nMaterials")?;
        table(&mut text, model.materials.iter().map(material).collect())?;
    }
    if !model.body.is_empty() {
        writeln!(text, "\nBones taken for")?;
        for (part, chains) in parts(&model.body) {
            let many = if chains.len() > 1 { "s" } else { "" };
            let bones: Vec<_> = chains.iter().map(|chain| chain.bones.join(" > ")).collect();
            writeln!(
                text,
                "  {} {part}{many}: {}",
                chains.len(),
                bones.join(", ")
            )?;
        }
    } else if model.bones > 0 {
        writeln!(text, "\nNo bone has a name that says what it is.")?;
    }
    if !model.clips.is_empty() {
        writeln!(text, "\nClips")?;
        let rows = model.clips.iter().map(|clip| {
            vec![
                clip.name.clone(),
                clip.used_as.clone(),
                format!("{:.2} s", clip.seconds),
                if clip.loops {
                    "loops"
                } else {
                    "ends elsewhere"
                }
                .to_owned(),
                clip.speed
                    .map_or_else(String::new, |speed| format!("{speed:.1} m/s")),
            ]
        });
        table(&mut text, rows.collect())?;
    }
    if let Some(solid) = &model.solid {
        writeln!(text, "\nSolid")?;
        writeln!(text, "  one that stands: {}", stands(solid))?;
        writeln!(text, "  a body that moves: {}", moves(solid))?;
    }
    if let Some(level) = &model.level {
        brought(&mut text, name, level)?;
    }
    if model.findings.is_empty() {
        writeln!(text, "\nNothing wrong was found.")?;
    } else {
        writeln!(text, "\nFound")?;
    }
    for (index, finding) in model.findings.iter().enumerate() {
        let grave = if finding.fault { "wrong" } else { "look" };
        writeln!(text, "  {}. {grave}: {}", index + 1, finding.what)?;
        if !finding.mend.is_empty() {
            writeln!(text, "     {}", finding.mend)?;
        }
    }
    Ok(text)
}

/// How solid a copy is that stands in a level.
fn stands(solid: &Solidity) -> String {
    let triangles = count(solid.triangles, "triangle");
    match solid.by {
        "nothing" => "nothing of it, as its file asks".to_owned(),
        "maker" => format!("the shapes that its file marks, {triangles}"),
        "fewer" => format!(
            "{triangles} for the {} that it has, at most {} from them",
            solid.of,
            length(solid.away)
        ),
        _ => format!("its own {triangles}"),
    }
}

/// How solid a body is that has the model.
fn moves(solid: &Solidity) -> String {
    match solid.hulls {
        0 => "the box around it".to_owned(),
        hulls if solid.fills < 0.02 => count(hulls, "hull"),
        hulls => format!(
            "{}, which fill hollows of up to {}",
            count(hulls, "hull"),
            length(solid.fills)
        ),
    }
}

/// What a level file brings into a scene.
fn brought(text: &mut String, name: &str, level: &Brought) -> fmt::Result {
    let own = name.split(".level.").next().unwrap_or(name);
    writeln!(
        text,
        "\nA level: scene.level(art::{}, WALLS) brings in",
        crate::catalog::constant(own)
    )?;
    let rows = level.models.iter().map(|model| {
        let short = model.name.rsplit('#').next().unwrap_or(&model.name);
        let mut solid = stands(&model.solid);
        for (many, how) in [(model.air, "not solid"), (model.boxes, "as a box")] {
            if many == model.copies && many > 0 {
                how.clone_into(&mut solid);
            } else if many > 0 {
                write!(solid, "; {many} {how}").expect("words go into a String");
            }
        }
        vec![
            short.to_owned(),
            count(model.solid.of, "triangle"),
            format!("stands {}", count(model.copies, "time")),
            format!("solid by {solid}"),
        ]
    });
    table(text, rows.collect())?;
    for lamp in &level.lamps {
        let reach = lamp
            .reach
            .map(|reach| format!(", reaches {}", length(reach)));
        let spot = lamp
            .spot
            .map(|half| format!(", a spot of {:.0} degrees", half * 2.0));
        writeln!(
            text,
            "  lamp {:?}: {:.0} cd{}{}",
            lamp.name,
            lamp.candela,
            reach.unwrap_or_default(),
            spot.unwrap_or_default()
        )?;
    }
    for camera in &level.cameras {
        writeln!(text, "  camera {:?}", camera.name)?;
    }
    if !level.marks.is_empty() {
        let mut marks = std::collections::BTreeMap::<&str, usize>::new();
        for mark in &level.marks {
            *marks.entry(&mark.name).or_default() += 1;
        }
        let marks = marks.iter().map(|(mark, many)| match many {
            1 => format!("{mark:?}"),
            _ => format!("{mark:?} ({many})"),
        });
        writeln!(text, "  marks {}", marks.collect::<Vec<_>>().join(", "))?;
    }
    for (object, values) in &level.properties {
        writeln!(text, "  properties of {object:?}: {values}")?;
    }
    Ok(())
}

/// The first line of a sheet.
pub(super) fn title(name: &str, model: &Appraisal) -> String {
    let size: [f32; 3] = std::array::from_fn(|axis| model.high[axis] - model.low[axis]);
    let faults = model
        .findings
        .iter()
        .filter(|finding| finding.fault)
        .count();
    format!(
        "{name}   {} high, {} wide, {} deep   {}, {}, {}, {}   {} wrong, {} to look at",
        length(size[1]),
        length(size[0]),
        length(size[2]),
        count(model.triangles, "triangle"),
        count(model.materials.len(), "material"),
        count(model.bones, "bone"),
        count(model.clips.len(), "clip"),
        faults,
        model.findings.len() - faults,
    )
}

fn facing(model: &Appraisal) -> String {
    let way = model.faces.way;
    let by = match model.faces.from {
        "gait" => "by the way its feet go",
        "feet" => "by its toes",
        "sides" => "by its left and right",
        _ => return "Nothing in the file says where its front is; a game takes -z for it.".into(),
    };
    let turn = match way {
        "+z" => "180",
        "-x" => "-90",
        "+x" => "90",
        _ => return format!("It faces -z, {by}, which is ahead in a game."),
    };
    format!(
        "It faces {way}, {by}: turn it with .turned_y(Angle::degrees({turn})). A Figure turns it by itself."
    )
}

fn material(own: &Wears) -> Vec<String> {
    let mut traits = Vec::new();
    for (has, word) in [
        (own.glows, "glows"),
        (own.two_sided, "two-sided"),
        (own.cut_out, "cut out"),
    ] {
        if has {
            traits.push(word);
        }
    }
    let maps: Vec<_> = own.maps.iter().map(picture).collect();
    vec![
        if own.name.is_empty() {
            "(no name)"
        } else {
            &own.name
        }
        .to_owned(),
        own.colour.clone(),
        format!("rough {:.2}", own.roughness),
        format!("metal {:.2}", own.metalness),
        count(own.triangles, "triangle"),
        traits.join(", "),
        maps.join(", "),
    ]
}

fn picture(map: &Picture) -> String {
    let [width, height] = map.size;
    let fine = map.per_metre.map_or_else(
        || " (a table)".to_owned(),
        |fine| format!(" ({fine:.0} to a metre)"),
    );
    format!("{} {width}x{height}{fine}", map.role)
}

/// The parts of a body in order, with every chain of bones of each.
fn parts(body: &[BodyPart]) -> Vec<(&'static str, Vec<&BodyPart>)> {
    let mut parts = Vec::<(&'static str, Vec<&BodyPart>)>::new();
    for own in body {
        match parts.iter_mut().find(|(part, _)| *part == own.part) {
            Some((_, chains)) => chains.push(own),
            None => parts.push((own.part, vec![own])),
        }
    }
    parts
}

fn table(text: &mut String, rows: Vec<Vec<String>>) -> fmt::Result {
    let columns = rows.first().map_or(0, Vec::len);
    let wide: Vec<usize> = (0..columns)
        .map(|column| {
            let words = rows.iter().map(|row| row[column].chars().count());
            words.max().unwrap_or(0)
        })
        .collect();
    for row in rows {
        let mut line = String::from("  ");
        for (word, wide) in row.iter().zip(&wide).filter(|(_, wide)| **wide > 0) {
            let word = super::panels::one_line(word);
            write!(line, "{word:wide$}  ")?;
        }
        writeln!(text, "{}", line.trim_end())?;
    }
    Ok(())
}

pub(crate) fn count(many: usize, one: &str) -> String {
    format!("{many} {one}{}", if many == 1 { "" } else { "s" })
}

fn length(metres: f32) -> String {
    if metres >= 1.0 {
        format!("{metres:.2} m")
    } else if metres >= 0.02 {
        format!("{:.0} cm", metres * 100.0)
    } else {
        format!("{:.1} mm", metres * 1000.0)
    }
}
