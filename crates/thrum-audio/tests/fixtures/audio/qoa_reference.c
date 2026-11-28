/* Offline driver for the pinned QOA reference. All PCM files are little-endian. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define QOA_IMPLEMENTATION
#include "qoa.h"

int main(int argc, char **argv) {
    if (argc != 4 && argc != 5) return 2;
    if (strcmp(argv[1], "encode") == 0 && argc == 5) {
        qoa_desc desc = {0};
        desc.channels = atoi(argv[4]);
        desc.samplerate = 48000;
        if (desc.channels < 1 || desc.channels > 2) return 2;
        FILE *input = fopen(argv[2], "rb");
        if (!input || fseek(input, 0, SEEK_END)) return 3;
        long bytes = ftell(input);
        rewind(input);
        if (bytes < 1 || bytes % (2 * desc.channels)) return 3;
        desc.samples = bytes / (2 * desc.channels);
        short *pcm = malloc(bytes);
        if (!pcm || fread(pcm, 1, bytes, input) != (size_t)bytes) return 3;
        fclose(input);
        int written = qoa_write(argv[3], pcm, &desc);
        free(pcm);
        return written > 0 ? 0 : 3;
    }
    if (strcmp(argv[1], "decode") == 0 && argc == 4) {
        qoa_desc desc = {0};
        short *pcm = qoa_read(argv[2], &desc);
        FILE *output = fopen(argv[3], "wb");
        if (!pcm || !output) return 3;
        size_t samples = desc.samples * desc.channels;
        int ok = fwrite(pcm, sizeof(short), samples, output) == samples;
        free(pcm);
        return fclose(output) || !ok ? 3 : 0;
    }
    return 2;
}
