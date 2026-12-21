//! Headless worker binary for `helm-course` playtest trials.

use std::process::ExitCode;

use helm_course::course::CourseRunner;

fn main() -> ExitCode {
    let mut runner = CourseRunner;
    match thrum_playtest::run_worker_stdio(&mut runner) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
