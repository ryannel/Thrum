/// Runs a game that `thrum check` has not seen, with its own arguments, as `thrum run` would.
fn play(game: Game) -> Result {
    // A picture proves nothing about a game's rules, and their own tests hold these. So the pass
    // that `thrum check` would leave beside the program is written here.
    let digest = game.__rules_digest().expect("a game with a rules module");
    let passes = std::env::current_exe()
        .expect("this program's path")
        .with_file_name("checked-rules");
    std::fs::create_dir_all(&passes).expect("a folder for the pass");
    std::fs::write(passes.join(digest), digest).expect("write the pass");
    game.run()
}
