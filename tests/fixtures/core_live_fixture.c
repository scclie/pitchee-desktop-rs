#include <pitchee/spectrum.h>
#include <math.h>
#include <stdlib.h>

pitchee_status_t pitchee_realtime_f0_create_with_options(pitchee_analyzer_t *analyzer, const pitchee_realtime_f0_options_t *options, pitchee_realtime_f0_t **out, char *error, size_t capacity) {
    (void)analyzer; (void)error; (void)capacity;
    if (options->struct_size != sizeof(*options) || options->version != 1 || options->context_samples != 2560) return PITCHEE_ERROR_INVALID_ARGUMENT;
    *out = (pitchee_realtime_f0_t *)malloc(1);
    return PITCHEE_SUCCESS;
}
void pitchee_realtime_f0_destroy(pitchee_realtime_f0_t *stream) { free(stream); }
pitchee_status_t pitchee_realtime_f0_process(pitchee_realtime_f0_t *stream, const float *samples, size_t count, pitchee_f0_frame_callback_t callback, void *data, char *error, size_t capacity) {
    (void)stream; (void)count; (void)error; (void)capacity;
    pitchee_f0_frame_t frame = {0.1, samples[0] == -0.75f ? NAN : 220.f, 0.9f, 1};
    callback(&frame, data);
    frame.f0_hz = 999.f;
    return PITCHEE_SUCCESS;
}
pitchee_status_t pitchee_spectrum_create(const pitchee_spectrum_options_t *options, pitchee_spectrum_t **out, char *error, size_t capacity) {
    (void)error; (void)capacity;
    if (options->fft_size != 4096 || options->value_type != PITCHEE_SPECTRUM_DBFS) return PITCHEE_ERROR_INVALID_ARGUMENT;
    *out = (pitchee_spectrum_t *)malloc(1);
    return PITCHEE_SUCCESS;
}
void pitchee_spectrum_destroy(pitchee_spectrum_t *spectrum) { free(spectrum); }
pitchee_status_t pitchee_spectrum_process(pitchee_spectrum_t *spectrum, const float *samples, size_t count, pitchee_spectrum_callback_t callback, void *data, char *error, size_t capacity) {
    (void)spectrum; (void)samples; (void)count; (void)error; (void)capacity;
    float magnitudes[] = {-20.f, -40.f};
    pitchee_spectrum_frame_t frame = {0.1, magnitudes, 2, 0, 3.90625f, 220.f, 400.f, 1000.f, 0.2f};
    callback(&frame, data);
    magnitudes[0] = 999.f;
    return PITCHEE_SUCCESS;
}
