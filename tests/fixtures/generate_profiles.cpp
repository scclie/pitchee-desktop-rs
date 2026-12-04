// synthetic serialization only, no audio, models, scoring or inference
#include "internal.hpp"
#include <pitchee/pitchee.h>
#include <fstream>

int main(int argc, char** argv) {
    if (argc != 2) return 1;
    for (const auto profile : {PITCHEE_SCORE_PROFILE_FEMINIZATION, PITCHEE_SCORE_PROFILE_MASCULINIZATION}) {
        const bool masculine = profile == PITCHEE_SCORE_PROFILE_MASCULINIZATION;
        pitchee::AnalysisResult result;
        result.model_version = "synthetic-serialization-only";
        result.score_profile = profile;
        result.source_sample_rate = 16000;
        result.source_channels = 1;
        result.source_seconds = result.analyzed_seconds = 2;
        result.has_f0 = true;
        result.f0_mean_hz = masculine ? 120 : 210;
        result.f0_standard_deviation_hz = 10;
        result.voiced_frame_count = result.voiced_window_count = 1;
        result.f0_windows.push_back({0, 0.05, true, result.f0_mean_hz});
        result.vfp_standard_score = masculine ? 30 : 80;
        result.window_count = 1;
        result.window_duration_seconds = 1.515;
        result.vfp_windows.push_back({0, 1.515, result.vfp_standard_score});
        result.naturalness_score = masculine ? 65 : 85;
        result.naturalness_window_duration_seconds = 1.515;
        result.naturalness_windows.push_back({0, 1.515, result.naturalness_score});
        result.score.base_score = masculine ? 70 : 75;
        result.score.final_score = masculine ? 72 : 78;
        result.score.score_rule = "synthetic-not-calculated";
        result.vad.segments.push_back({0, 2, 0, 2});
        result.vad.speech_seconds = 2;
        result.vad.silero_segment_count = 1;
        std::ofstream output(std::string(argv[1]) + (masculine ? "/native-masculinization.json" : "/native-feminization.json"));
        output << pitchee::result_to_json(result) << '\n';
        if (!output) return 2;
    }
}
