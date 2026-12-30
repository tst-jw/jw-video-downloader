#include "mp3_encoder.h"
#include <lame/lame.h>
#include <stdlib.h>
#include <limits.h>
#include <string.h>

enum { MAX_FRAMES=4096, OUT_CAPACITY=32768 };
struct jwvd_mp3 {
    lame_t lame;
    jwvd_mp3_sink sink;
    void *context;
    int channels, failed, finished;
    unsigned long long frames;
    unsigned char output[OUT_CAPACITY];
    int16_t scratch[MAX_FRAMES*2];
};
jwvd_mp3 *jwvd_mp3_create(int hz,int channels,int bitrate,jwvd_mp3_sink sink,void *context) {
    if (hz<8000 || hz>192000 || (channels!=1 && channels!=2)
        || (bitrate!=96 && bitrate!=128 && bitrate!=192) || !sink) return NULL;
    jwvd_mp3 *s=calloc(1,sizeof *s);
    if (!s) return NULL;
    s->lame=lame_init(); s->channels=channels; s->sink=sink; s->context=context;
    if (!s->lame) { free(s); return NULL; }
    if (lame_set_in_samplerate(s->lame,hz)<0 || lame_set_out_samplerate(s->lame,44100)<0
        || lame_set_num_channels(s->lame,channels)<0 || lame_set_brate(s->lame,bitrate)<0
        || lame_set_mode(s->lame,channels==1?MONO:JOINT_STEREO)<0
        || lame_set_VBR(s->lame,vbr_off)<0 || lame_set_quality(s->lame,3)<0
        || lame_set_bWriteVbrTag(s->lame,0)<0 || lame_init_params(s->lame)<0) {
        jwvd_mp3_destroy(s); return NULL;
    }
    return s;
}
static int deliver(jwvd_mp3 *s,int bytes) {
    if (bytes<0 || (bytes>0 && s->sink(s->output,(size_t)bytes,s->context)!=0)) {
        s->failed=1;return -1;
    }
    return 0;
}
int jwvd_mp3_write(jwvd_mp3 *s,const int16_t *pcm,size_t n) {
    if (!s || s->failed || s->finished) return -1;
    if (!pcm || !n || n>MAX_FRAMES || ULLONG_MAX-s->frames<n) { s->failed=1;return -1; }
    memcpy(s->scratch,pcm,n*(size_t)s->channels*sizeof *pcm);
    int result = s->channels==1
        ? lame_encode_buffer(s->lame,s->scratch,s->scratch,(int)n,s->output,OUT_CAPACITY)
        : lame_encode_buffer_interleaved(s->lame,s->scratch,(int)n,s->output,OUT_CAPACITY);
    if (deliver(s,result)!=0) return -1;
    s->frames+=n;return 0;
}
int jwvd_mp3_finish(jwvd_mp3 *s) {
    if (!s || s->failed || s->finished || !s->frames) return -1;
    s->finished=1;return deliver(s,lame_encode_flush(s->lame,s->output,OUT_CAPACITY));
}
void jwvd_mp3_destroy(jwvd_mp3 *s) {
    if (!s) return;
    if (s->lame) lame_close(s->lame);
    free(s);
}
