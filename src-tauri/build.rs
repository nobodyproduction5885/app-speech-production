fn main() {
    let commands = &["project_create", "project_open", "project_close", "project_snapshot", "project_apply", "script_import", "take_import", "voice_inventory", "speech_plan", "speech_generate", "speech_batch", "speech_cancel", "take_waveform", "project_export", "project_backup", "project_restore", "project_verify"];
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(commands)
    )).expect("Tauri build metadata and application permissions must validate");
}
