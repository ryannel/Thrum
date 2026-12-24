//! Game authoring command integration tests.

mod arrival;
mod book;
mod change_and_see;
mod cloth;
mod code_reload_recordings;
mod code_reload_world;
mod command_table;
mod content_report;
mod dev_changes;
mod dev_cost;
mod dev_fixture;
mod dev_messages;
mod dev_reads;
mod discovery;
mod effect_files_cli;
mod export_guards;
mod figures;
mod frame_costs_cli;
mod input_trace_cli;
mod match_dev_authority;
mod match_dev_network;
mod match_dev_reads;
mod match_invites;
mod match_lobby;
mod match_pause;
mod match_profiles;
mod match_rehearsal;
mod match_roster;
mod match_saves;
mod match_world;
mod named_commands;
mod one_engine;
mod playtest_worker;
mod serve_contract;
mod shader_values_cli;
mod sheet_groups_cli;
mod sound_catalog;
mod templates;
mod tools_page;
mod version_match;
mod whole_game_trace_cli;

mod match_prediction;
mod match_prediction_3d;
mod rules_refusal;

// An inline module lets change_and_see check the proc macro in the real compiler.
mod rules {
    pub(crate) const PORT: u32 = 3;
}
