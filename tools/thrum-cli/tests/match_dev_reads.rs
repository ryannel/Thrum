use crate::match_rehearsal::rehearsal;

#[test]
fn committed_match_reads_rehearsal() {
    rehearsal(
        "game::multiplayer::tests::dev_reads::live_match_worlds_expose_committed_dev_reads_without_accepting_writes",
        "host and guest confirmed digest",
    );
}
