use pitchee_desktop_rs::{
    preferences::{CURRENT_ONBOARDING_VERSION, ConfigStore, VoicePreference},
    ui::onboarding::{CHOICES, FINISH, PROMPT, SUBTITLE, TITLE},
};

#[test]
fn source_choices_copy_and_version_reach_the_actual_ui_and_store() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/android_onboarding.json")).unwrap();
    assert_eq!(fixture["onboarding_version"], CURRENT_ONBOARDING_VERSION);
    for (resource, rendered) in [
        ("onboarding_preferences_title", TITLE),
        ("onboarding_preferences_subtitle", SUBTITLE),
        ("onboarding_preferences_prompt", PROMPT),
        ("onboarding_finish_setup", FINISH),
    ] {
        assert_eq!(fixture["strings"][resource], rendered);
    }
    let directory = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(
        directory
            .path()
            .join("pitchee-desktop/voice_preferences.json"),
    );
    for (index, choice) in fixture["choices"].as_array().unwrap().iter().enumerate() {
        assert_eq!(choice["title"], CHOICES[index].0);
        assert_eq!(choice["description"], CHOICES[index].1);
        let preference = VoicePreference::from_raw(choice["raw"].as_str()).unwrap();
        assert_eq!(VoicePreference::ALL[index], preference);
        store.complete(preference).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(store.path()).unwrap()).unwrap();
        assert_eq!(json["voice_preference"], choice["raw"]);
        assert_eq!(
            json["onboarding_completed_version"],
            fixture["onboarding_version"]
        );
        assert!(store.load().unwrap().has_completed_onboarding());
    }
}
