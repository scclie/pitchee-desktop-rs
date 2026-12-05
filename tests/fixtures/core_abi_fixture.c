/* signatures match Core cbee33f's pitchee.h, and counters catch ownership mistakes */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <pitchee/pitchee.h>

static int destroyed;
static int freed;
static int created;
int fixture_destroyed(void) { return destroyed; }
int fixture_freed(void) { return freed; }
int fixture_created(void) { return created; }
int fixture_feminization(void) { return PITCHEE_SCORE_PROFILE_FEMINIZATION; }
int fixture_masculinization(void) { return PITCHEE_SCORE_PROFILE_MASCULINIZATION; }

static int mode;
static int calls;
static const float *expected_samples;
static size_t expected_count;
static int32_t expected_rate, expected_channels;
static pitchee_score_profile_t expected_profile;
void fixture_mode(int value) { mode = value; }
int fixture_calls(void) { return calls; }
void fixture_expect(const float *samples, size_t count, int32_t rate, int32_t channels,
    pitchee_score_profile_t profile) {
    expected_samples = samples; expected_count = count; expected_rate = rate;
    expected_channels = channels; expected_profile = profile;
}
size_t fixture_layout(int index) {
    const size_t values[] = {sizeof(pitchee_progress_stage_t), sizeof(pitchee_progress_t),
        _Alignof(pitchee_progress_t), offsetof(pitchee_progress_t, stage),
        offsetof(pitchee_progress_t, completed), offsetof(pitchee_progress_t, total),
        offsetof(pitchee_progress_t, fraction), sizeof(pitchee_vad_segment_t),
        _Alignof(pitchee_vad_segment_t), offsetof(pitchee_vad_segment_t, start_seconds),
        offsetof(pitchee_vad_segment_t, end_seconds)};
    return values[index];
}
static void progress(pitchee_progress_callback_t callback, void *data) {
    if (!callback) return;
    pitchee_progress_t p = {PITCHEE_PROGRESS_STAGE_LOADING_AUDIO, UINT64_MAX, UINT64_MAX - 1, 0.25};
    if (mode == 1 || mode == 9) { callback(NULL, data); callback(&p, data); return; }
    if (mode == 2) p.fraction = NAN;
    if (mode == 3) p.fraction = -0.1;
    if (mode == 4) p.fraction = 1.1;
    if (mode == 19) p.fraction = INFINITY;
    if (mode == 20) p.fraction = -INFINITY;
    if (mode == 8) { callback(&p, data); callback(NULL, data); callback(&p, data); return; }
    const pitchee_progress_stage_t stages[] = {
        PITCHEE_PROGRESS_STAGE_LOADING_AUDIO, PITCHEE_PROGRESS_STAGE_RESAMPLING_AUDIO,
        PITCHEE_PROGRESS_STAGE_ANALYZING_F0, PITCHEE_PROGRESS_STAGE_DETECTING_SPEECH,
        PITCHEE_PROGRESS_STAGE_PREPARING_VFP_WINDOWS, PITCHEE_PROGRESS_STAGE_EXTRACTING_VFP_EMBEDDINGS,
        PITCHEE_PROGRESS_STAGE_CLASSIFYING_VFP_WINDOWS, PITCHEE_PROGRESS_STAGE_PREPARING_NATURALNESS_WINDOWS,
        PITCHEE_PROGRESS_STAGE_EXTRACTING_NATURALNESS_EMBEDDINGS, PITCHEE_PROGRESS_STAGE_SCORING_NATURALNESS_WINDOWS,
        PITCHEE_PROGRESS_STAGE_CALCULATING_SCORES, PITCHEE_PROGRESS_STAGE_SERIALIZING_RESULT,
        PITCHEE_PROGRESS_STAGE_COMPLETED, PITCHEE_PROGRESS_STAGE_PREPARING_VOICE_HEALTH,
        PITCHEE_PROGRESS_STAGE_EXTRACTING_VOICE_HEALTH_EMBEDDINGS, PITCHEE_PROGRESS_STAGE_SCORING_VOICE_HEALTH};
    for (size_t i = 0; i < sizeof(stages) / sizeof(stages[0]); ++i) {
        p.stage = stages[i]; callback(&p, data);
    }
    p.stage = (pitchee_progress_stage_t)-123; p.completed = 0; p.total = 0; p.fraction = 0;
    callback(&p, data);
    p.fraction = 1; callback(&p, data);
    p.fraction = INFINITY;
}

pitchee_status_t pitchee_analyze_pcm(pitchee_analyzer_t *analyzer, const float *samples,
    size_t count, int32_t rate, int32_t channels, pitchee_score_profile_t profile,
    pitchee_progress_callback_t callback, void *data, char **json, char *error, size_t capacity) {
    (void)error; (void)capacity;
    ++calls;
    if (!analyzer || samples != expected_samples || count != expected_count || rate != expected_rate
        || channels != expected_channels || profile != expected_profile || (!!callback != !!data)) return 97;
    progress(callback, data);
    if (mode == 6 || mode == 22) return mode == 22 ? 7 : 0;
    *json = strdup(mode == 7 || mode == 21 ? "\xff" : "{\"fixture\":true}");
    return mode == 5 || mode == 9 || mode == 21 ? 7 : 0;
}

pitchee_status_t pitchee_analyzer_detect_vad(pitchee_analyzer_t *analyzer, const float *samples,
    size_t count, int32_t rate, int32_t channels, pitchee_vad_segment_callback_t callback,
    void *data, char *error, size_t capacity) {
    (void)error; (void)capacity;
    ++calls;
    if (!analyzer || samples != expected_samples || count != expected_count || rate != expected_rate
        || channels != expected_channels || !callback || !data) return 97;
    if (mode == 10) return 0;
    pitchee_vad_segment_t segment = {3.25, 4.5};
    callback(&segment, data);
    segment.start_seconds = 1; segment.end_seconds = 2;
    if (mode == 11 || mode == 17) callback(NULL, data);
    if (mode == 12) segment.start_seconds = NAN;
    if (mode == 13) segment.start_seconds = -1;
    if (mode == 14) segment.start_seconds = 3;
    if (mode == 15) segment.end_seconds = NAN;
    if (mode == 18) segment.end_seconds = INFINITY;
    callback(&segment, data);
    segment.start_seconds = -100; segment.end_seconds = -200;
    return mode == 16 || mode == 17 ? 7 : 0;
}

pitchee_status_t pitchee_analyzer_create(const char *models, int32_t threads, int32_t coreml,
    float low, float high, float confidence, pitchee_analyzer_t **out, char *error, size_t capacity) {
    (void)error; (void)capacity;
    ++created;
    int alternate = !strcmp(models, "alternate");
    if (threads != (alternate ? 7 : 2) || coreml != 0 || low != (alternate ? 80.0f : 75.0f)
        || high != (alternate ? 420.0f : 600.0f) || confidence != (alternate ? 0.7f : 0.9f))
        return 97;
    if (!strcmp(models, "null-init")) return 0;
    *out = malloc(1);
    if (!strcmp(models, "error-init")) return 4;
    return 0;
}

void pitchee_analyzer_destroy(pitchee_analyzer_t *analyzer) {
    ++destroyed;
    free(analyzer);
}

pitchee_status_t pitchee_analyze_wav_file(pitchee_analyzer_t *analyzer, const char *path, pitchee_score_profile_t profile,
    pitchee_progress_callback_t callback, void *data, char **json, char *error, size_t capacity) {
    pitchee_score_profile_t expected = !strcmp(path, "masculine")
        ? PITCHEE_SCORE_PROFILE_MASCULINIZATION : PITCHEE_SCORE_PROFILE_FEMINIZATION;
    if (!analyzer || profile != expected || (!!callback != !!data)) return 97;
    if (!strcmp(path, "progress")) {
        if (!callback || !data) return 97;
        progress(callback, data);
        *json = strdup("{\"fixture\":true}");
        return mode == 5 || mode == 9 ? 7 : 0;
    }
    if (callback || data) return 97;
    if (!strcmp(path, "null-json")) return 0;
    if (!strcmp(path, "invalid-utf8")) {
        *json = malloc(2);
        (*json)[0] = (char)0xff;
        (*json)[1] = 0;
        return 0;
    }
    *json = strdup("{\"fixture\":true}");
    if (!strcmp(path, "error-json")) {
        /* leave out the NUL so the test catches reads past the buffer */
        memset(error, 'x', capacity);
        return 7;
    }
    return 0;
}

#ifndef OMIT_STRING_FREE
void pitchee_string_free(char *value) {
    ++freed;
    free(value);
}
#endif
