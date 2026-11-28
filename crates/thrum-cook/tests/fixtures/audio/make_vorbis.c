/* Offline fixture recipe. Reads signed 16-bit little-endian PCM on a little-endian host. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <vorbis/vorbisenc.h>

static void pages(ogg_stream_state *stream, int flush) {
    ogg_page page;
    while (flush ? ogg_stream_flush(stream, &page) : ogg_stream_pageout(stream, &page)) {
        if (fwrite(page.header, 1, page.header_len, stdout) != (size_t)page.header_len ||
            fwrite(page.body, 1, page.body_len, stdout) != (size_t)page.body_len)
            exit(3);
    }
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    const int rate = atoi(argv[1]), channels = atoi(argv[2]);
    if (rate <= 0 || channels < 1 || channels > 2) return 2;
    vorbis_info info;
    vorbis_info_init(&info);
    if (vorbis_encode_init_vbr(&info, channels, rate, 0.7f)) return 3;
    vorbis_comment comment;
    vorbis_comment_init(&comment);
    vorbis_dsp_state dsp;
    vorbis_block block;
    ogg_stream_state stream;
    if (vorbis_analysis_init(&dsp, &info) || vorbis_block_init(&dsp, &block) ||
        ogg_stream_init(&stream, 1701)) return 3;
    ogg_packet ident, comments, setup, packet;
    if (vorbis_analysis_headerout(&dsp, &comment, &ident, &comments, &setup)) return 3;
    ogg_stream_packetin(&stream, &ident);
    ogg_stream_packetin(&stream, &comments);
    ogg_stream_packetin(&stream, &setup);
    pages(&stream, 1);
    int16_t pcm[1024 * 2];
    size_t frames;
    do {
        frames = fread(pcm, sizeof(int16_t) * channels, 1024, stdin);
        if (ferror(stdin)) return 3;
        if (frames) {
            float **buffer = vorbis_analysis_buffer(&dsp, (int)frames);
            for (size_t i = 0; i < frames; ++i)
                for (int ch = 0; ch < channels; ++ch)
                    buffer[ch][i] = pcm[i * channels + ch] / 32768.0f;
        }
        vorbis_analysis_wrote(&dsp, (int)frames);
        while (vorbis_analysis_blockout(&dsp, &block) == 1) {
            vorbis_analysis(&block, NULL);
            vorbis_bitrate_addblock(&block);
            while (vorbis_bitrate_flushpacket(&dsp, &packet)) {
                ogg_stream_packetin(&stream, &packet);
                pages(&stream, 0);
            }
        }
    } while (frames);
    pages(&stream, 1);
    ogg_stream_clear(&stream);
    vorbis_block_clear(&block);
    vorbis_dsp_clear(&dsp);
    vorbis_comment_clear(&comment);
    vorbis_info_clear(&info);
    return 0;
}
