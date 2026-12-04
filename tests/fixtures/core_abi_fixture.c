/* signatures match Core cbee33f's pitchee.h, and counters catch ownership mistakes */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <pitchee/pitchee.h>

static int destroyed;
static int freed;
static int created;
int fixture_destroyed(void) { return destroyed; }
int fixture_freed(void) { return freed; }
int fixture_created(void) { return created; }
int fixture_feminization(void) { return PITCHEE_SCORE_PROFILE_FEMINIZATION; }
int fixture_masculinization(void) { return PITCHEE_SCORE_PROFILE_MASCULINIZATION; }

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
    if (!analyzer || profile != expected || callback || data) return 97;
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
