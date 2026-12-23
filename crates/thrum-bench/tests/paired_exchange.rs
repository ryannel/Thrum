//! The exchange between the paired timing driver and the programs it times, with shell scripts
//! standing in for programs that draw.

use std::{collections::BTreeMap, fs, io::Cursor, path::PathBuf};

use thrum_bench::paired::{
    Answer, Frame, PairedError,
    exchange::{ExchangeError, Launcher, Prepare, Prepared, Program, REPLY_PREFIX, Reply, serve},
    report::Report,
    run::{Plan, RunError, Stopped, time},
};

/// A program that answers the exchange without this crate, as `docs/PAIRED-TIMING.md` describes
/// it. `COST` is its GPU time in tenths of a millisecond and `FAULT` how it misbehaves at frame 5.
const SCRIPT: &str = r#"
while IFS= read -r line; do
  case "$line" in
    *prepare*)
      echo "loading"
      echo 'paired-timing {"prepared":{"frames":'"${FRAMES:-40}"',"settings":{"mode":"'"$COST"'"}}}' ;;
    *draw*)
      n=${line#*:}; n=${n%\}}
      echo "begin $NAME $n" >> "$TURNS"
      if [ "$n" = 5 ]; then
        case "${FAULT:-}" in
          silent) exec sleep 60 ;;
          gone) exit 3 ;;
          wrong) n=4 ;;
          failed) echo 'paired-timing {"failed":"the GPU went away"}'; continue ;;
          nonsense) echo 'paired-timing {"finish":5}'; continue ;;
        esac
      fi
      echo "end $NAME $n" >> "$TURNS"
      echo 'paired-timing {"finished":{"frame":'"$n"',"pose":['"$n"'],"output":[2560,1440],"drawn":'"${DRAWN:-[1280,720]}"',"gpu_ms":'"$COST.$((n % 3))"',"cpu_ms":1,"draw_calls":{"main":'"$COST"'}}}' ;;
    *stop*) exit 0 ;;
  esac
done
"#;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("paired-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).expect("folder");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn version(folder: &Folder, name: &str, cost: u32, extra: &[(&str, &str)]) -> Launcher {
    let mut variables = BTreeMap::from([
        ("NAME".to_owned(), name.to_owned()),
        ("COST".to_owned(), cost.to_string()),
        (
            "TURNS".to_owned(),
            folder.0.join("turns").to_string_lossy().into_owned(),
        ),
    ]);
    variables.extend(
        extra
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    );
    Launcher {
        name: name.to_owned(),
        build: format!("the {name} script"),
        command: ["/bin/sh", "-c", SCRIPT].map(Into::into).to_vec(),
        folder: folder.0.clone(),
        variables,
    }
}

fn plan(versions: [Launcher; 2]) -> Plan {
    Plan {
        versions,
        others: Vec::new(),
        walk: Prepare {
            walk: "river".to_owned(),
            output: [2560, 1440],
            scale_percent: 50,
            sun_hour: Some(9.5),
        },
        shares: 1,
        resolve_ms: 0.5,
        seconds: 1.0,
        prepare_patience: 20.0,
        frame_patience: 20.0,
    }
}

#[test]
fn two_programs_take_turns_and_the_report_holds_what_the_design_lists() {
    let folder = Folder::new("turns");
    let plan = plan([
        version(&folder, "main", 20, &[]),
        version(&folder, "mine", 17, &[]),
    ]);
    let [record] =
        <[_; 1]>::try_from(time(&plan, &folder.0).expect("a finished run")).expect("one record");
    assert_eq!(record.stopped, Stopped::Resolved);
    assert_eq!(record.finding.answer, Answer::Faster);
    assert!((record.finding.gap.interval.median + 3.0).abs() < 1.0e-9);
    let memory = record
        .launches
        .iter()
        .flat_map(|launch| launch.memory_bytes);
    assert!(
        memory
            .into_iter()
            .all(|bytes| bytes.is_some() == cfg!(target_os = "macos"))
    );
    // Two rounds of both kinds, and which kind goes first changes.
    let kinds: Vec<_> = record.launches.iter().map(|launch| launch.copy).collect();
    assert_eq!(kinds, [false, true, true, false]);

    // Every frame begins only after the frame before it has ended, and the lead changes.
    let turns = fs::read_to_string(folder.0.join("turns")).expect("turns");
    let lines: Vec<_> = turns.lines().collect();
    assert_eq!(lines.len(), 4 * 2 * 40 * 2);
    for turn in lines.chunks(2) {
        assert_eq!(turn[0].strip_prefix("begin"), turn[1].strip_prefix("end"));
    }
    let leaders: Vec<_> = lines[..4 * 40].chunks(4).map(|pair| pair[0]).collect();
    assert_eq!(
        leaders[..3],
        ["begin main 0", "begin mine 1", "begin main 2"]
    );

    let report = Report::of(&record);
    assert_eq!(report.launches, [2, 2]);
    assert_eq!(report.walk_frames, 40);
    assert_eq!(report.finding.gap.pairs, 80);
    assert_eq!(report.versions[1].settings["mode"], "17");
    assert_eq!(report.versions[1].draw_calls["main"], 17);
    let text = report.to_string();
    for part in [
        "`mine` is faster than `main` by 3.00 ms",
        "2560 x 1440 drawn at 50%, Sun at 9.5 h",
        "against its own copy",
        "The run can resolve",
        "the main script",
        "Median processor time",
        "Draw calls",
        "Peak memory",
        "at a load of",
        "does not say how steadily frames reach a display",
    ] {
        assert!(text.contains(part), "no {part:?} in:\n{text}");
    }
}

#[test]
fn a_run_that_cannot_tell_says_what_it_could_resolve() {
    let folder = Folder::new("same");
    let versions = [
        version(&folder, "main", 20, &[]),
        version(&folder, "again", 20, &[]),
    ];
    let [record] = <[_; 1]>::try_from(time(&plan(versions), &folder.0).expect("a finished run"))
        .expect("one record");
    assert_eq!(record.finding.answer, Answer::CannotTell);
    let text = Report::of(&record).to_string();
    assert!(
        text.starts_with("# Cannot tell `again` from `main`: this run resolves 0.00 ms"),
        "{text}"
    );
}

/// How a run ends when the second program misbehaves at frame 5.
fn fault(name: &str) -> RunError {
    let folder = Folder::new(name);
    let mut plan = plan([
        version(&folder, "main", 20, &[]),
        version(&folder, "mine", 20, &[("FAULT", name)]),
    ]);
    if name == "silent" {
        plan.frame_patience = 1.5;
    }
    let error = time(&plan, &folder.0).expect_err("no answer");
    assert!(error.to_string().contains("`mine`"), "{error}");
    assert!(!error.to_string().contains("`main`"), "{error}");
    error
}

#[test]
fn a_program_that_stops_answering_ends_the_run_by_name() {
    let silent = fault("silent");
    assert!(
        matches!(&silent, RunError::Exchange(ExchangeError::Silent { asked, .. }) if asked == "frame 5"),
        "{silent}"
    );
    let gone = fault("gone");
    assert!(
        matches!(&gone, RunError::Exchange(ExchangeError::Ended { asked, .. }) if asked == "frame 5"),
        "{gone}"
    );
}

#[test]
fn a_program_that_answers_for_the_wrong_frame_ends_the_run_by_name() {
    let wrong = fault("wrong");
    assert_eq!(wrong.to_string(), "`mine` answered frame 5 with frame 4");
    let failed = fault("failed");
    assert_eq!(
        failed.to_string(),
        "`mine` failed at frame 5: the GPU went away"
    );
    let nonsense = fault("nonsense");
    assert!(matches!(
        nonsense,
        RunError::Exchange(ExchangeError::WrongAnswer { .. })
    ));
}

#[test]
fn versions_that_draw_different_walks_or_sizes_are_refused() {
    let folder = Folder::new("walks");
    let run = |extra: &[(&str, &str)]| {
        let versions = [
            version(&folder, "main", 20, &[]),
            version(&folder, "mine", 20, extra),
        ];
        time(&plan(versions), &folder.0).expect_err("refused")
    };
    assert!(matches!(
        run(&[("FRAMES", "39")]),
        RunError::Paired(PairedError::FrameCount {
            frames: [40, 39],
            ..
        })
    ));
    assert!(matches!(
        run(&[("DRAWN", "[2560,1440]")]),
        RunError::Paired(PairedError::Size { .. })
    ));
}

struct Still;

impl Program for Still {
    type Error = String;
    fn prepare(&mut self, request: &Prepare) -> Result<Prepared, String> {
        assert_eq!(request.sun_hour, None);
        Ok(Prepared {
            frames: 2,
            settings: BTreeMap::new(),
        })
    }
    fn draw(&mut self, frame: u32) -> Result<Frame, String> {
        if frame == 1 {
            return Err("no such frame".to_owned());
        }
        Ok(Frame {
            frame,
            pose: vec![0.0],
            output: [4, 2],
            drawn: [2, 1],
            gpu_ms: 1.0,
            cpu_ms: 1.0,
            draw_calls: BTreeMap::new(),
        })
    }
}

#[test]
fn a_program_that_uses_this_crate_answers_the_documented_messages() {
    let asked = r#"{"prepare":{"walk":"still","output":[4,2],"scale_percent":50}}
{"draw":0}
{"draw":1}
"stop"
{"draw":0}
"#;
    let mut answered = Vec::new();
    serve(&mut Still, Cursor::new(asked), &mut answered).expect("serve");
    let answered = String::from_utf8(answered).expect("text");
    let replies: Vec<Reply> = answered
        .lines()
        .map(|line| line.strip_prefix(REPLY_PREFIX).expect("prefix"))
        .map(|line| serde_json::from_str(line).expect("reply"))
        .collect();
    assert_eq!(replies.len(), 3, "nothing is drawn after stop");
    assert!(matches!(&replies[0], Reply::Prepared(prepared) if prepared.frames == 2));
    assert!(matches!(&replies[1], Reply::Finished(frame) if frame.frame == 0));
    assert_eq!(replies[2], Reply::Failed("no such frame".to_owned()));
}

#[test]
fn further_versions_share_the_copys_launches() {
    let folder = Folder::new("others");
    let mut plan = plan([
        version(&folder, "main", 20, &[]),
        version(&folder, "same", 20, &[]),
    ]);
    plan.others = vec![version(&folder, "mine", 17, &[])];
    let records = time(&plan, &folder.0).expect("a finished run");
    let found: Vec<_> = records
        .iter()
        .map(|record| {
            let copies = record.launches.iter().filter(|launch| launch.copy).count();
            (
                record.plan.versions[1].name.as_str(),
                record.finding.answer,
                [record.launches.len() - copies, copies],
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("same", Answer::CannotTell, [2, 2]),
            ("mine", Answer::Faster, [2, 2]),
        ]
    );
    // Three kinds of launch, twice each: the copy ran once for both.
    let turns = fs::read_to_string(folder.0.join("turns")).expect("turns");
    assert_eq!(turns.lines().count(), 6 * 2 * 40 * 2);
}

#[test]
fn launches_that_share_the_walk_draw_every_frame_between_them() {
    let folder = Folder::new("shares");
    let mut plan = plan([
        version(&folder, "main", 20, &[]),
        version(&folder, "mine", 17, &[]),
    ]);
    plan.shares = 2;
    let records = time(&plan, &folder.0).expect("a finished run");
    let drawn: Vec<Vec<u32>> = records[0]
        .launches
        .iter()
        .filter(|launch| !launch.copy)
        .map(|launch| launch.launch.frames[1].iter().map(|f| f.frame).collect())
        .collect();
    let every_second = |from| (from..40).step_by(2).collect::<Vec<u32>>();
    assert_eq!(drawn, [every_second(0), every_second(1)]);
    assert_eq!(records[0].finding.gap.pairs, 40);
    assert_eq!(records[0].finding.answer, Answer::Faster);
}
