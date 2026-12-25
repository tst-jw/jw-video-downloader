#import "WhisperNative.h"
#if TARGET_OS_IOS && !TARGET_OS_SIMULATOR
#include "whisper.h"
#include <limits.h>
static NSString *stamp(int64_t ticks) {
    long long ms=(long long)ticks*10;
    return [NSString stringWithFormat:@"%02lld:%02lld:%02lld,%03lld",ms/3600000,(ms/60000)%60,(ms/1000)%60,ms%1000];
}
static bool cancelled(void *opaque) {
    return [(__bridge NSProgress *)opaque isCancelled];
}
NSString *JWVDWhisperSRT(NSString *model, NSData *pcm, NSProgress *progress) {
    if (pcm.length==0 || pcm.length%sizeof(float) || pcm.length/sizeof(float)>INT_MAX || progress.cancelled) return nil;
    whisper_context_params c=whisper_context_default_params();
    c.use_gpu=false;
    whisper_context *ctx=whisper_init_from_file_with_params(model.fileSystemRepresentation,c);
    if (!ctx) return nil;
    whisper_full_params p=whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
    p.n_threads=2;p.language="auto";p.print_progress=false;p.print_realtime=false;p.print_timestamps=false;
    p.abort_callback=cancelled;p.abort_callback_user_data=(__bridge void *)progress;
    int rc=whisper_full(ctx,p,(const float*)pcm.bytes,(int)(pcm.length/sizeof(float)));
    NSMutableString *s=[NSMutableString string];
    if (rc==0 && !progress.cancelled) {
        for(int i=0;i<whisper_full_n_segments(ctx);i++){
            const char *raw=whisper_full_get_segment_text(ctx,i);
            NSString *t=raw?[NSString stringWithUTF8String:raw]:nil;
            if(t.length) [s appendFormat:@"%d\n%@ --> %@\n%@\n\n",i+1,stamp(whisper_full_get_segment_t0(ctx,i)),stamp(whisper_full_get_segment_t1(ctx,i)),[t stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet]];
        }
    }
    whisper_free(ctx);
    return rc==0 && !progress.cancelled && s.length ? s : nil;
}
#endif
