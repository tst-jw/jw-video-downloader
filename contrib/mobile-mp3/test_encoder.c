#include "mp3_encoder.h"
#include <stdio.h>
#include <stdlib.h>
#include <math.h>
#include <string.h>
#include <assert.h>
static int sink(const uint8_t *p,size_t n,void *context) {
    return fwrite(p,1,n,(FILE *)context)==n?0:-1;
}
static int bad_sink(const uint8_t *p,size_t n,void *context) {(void)p;(void)n;(void)context;return -1;}
int main(int argc,char **argv) {
    assert(argc==2);
    int rates[]={96,128,192};
    int16_t pcm[4096*2];
    for (int channels=1;channels<=2;channels++) for (int r=0;r<3;r++) {
        char path[4096];snprintf(path,sizeof path,"%s/%dch-%d.mp3",argv[1],channels,rates[r]);
        FILE *f=fopen(path,"wb");assert(f);
        jwvd_mp3 *enc=jwvd_mp3_create(44100,channels,rates[r],sink,f);assert(enc);
        int start=0;
        while(start<88200) {
            int n=88200-start;if(n>4096)n=4096;
            for(int i=0;i<n;i++)for(int ch=0;ch<channels;ch++)
                pcm[i*channels+ch]=(int16_t)(5000*sin(6.283185307179586*(ch==0?440:660)*(start+i)/44100.0));
            assert(jwvd_mp3_write(enc,pcm,(size_t)n)==0);start+=n;
        }
        assert(jwvd_mp3_finish(enc)==0);assert(jwvd_mp3_finish(enc)<0);
        assert(jwvd_mp3_write(enc,pcm,1)<0);
        jwvd_mp3_destroy(enc);assert(fclose(f)==0);
    }
    assert(!jwvd_mp3_create(0,1,128,sink,NULL));
    assert(!jwvd_mp3_create(44100,3,128,sink,NULL));
    assert(!jwvd_mp3_create(44100,1,999,sink,NULL));
    assert(!jwvd_mp3_create(44100,1,128,NULL,NULL));
    jwvd_mp3 *enc=jwvd_mp3_create(44100,1,128,bad_sink,NULL);assert(enc);
    assert(jwvd_mp3_finish(enc)<0);
    int failed=0;
    for(int i=0;i<5;i++) if(jwvd_mp3_write(enc,pcm,4096)<0){failed=1;break;}
    assert(failed||jwvd_mp3_finish(enc)<0);
    jwvd_mp3_destroy(enc);
    puts("PASS six encodes, invalid arguments, empty stream, sink error and finished state");
}
