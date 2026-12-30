#include <jni.h>
#include <stdint.h>
extern int32_t jwvd_whisper_run(const char*,const char*,const char*,const char*,int32_t);
extern void jwvd_whisper_cancel(void);
extern void jwvd_whisper_reset(void);
JNIEXPORT jint JNICALL Java_org_jwvd_portability_qa_WhisperNative_transcribe(JNIEnv* e,jclass c,jstring model,jstring pcm,jstring out,jstring lang,jint threads){
    (void)c;
    if(!model||!pcm||!out||!lang)return -1;
    const char *m=(*e)->GetStringUTFChars(e,model,0),*p=(*e)->GetStringUTFChars(e,pcm,0),*o=(*e)->GetStringUTFChars(e,out,0),*l=(*e)->GetStringUTFChars(e,lang,0);
    int rc=-1;if(m&&p&&o&&l)rc=jwvd_whisper_run(m,p,o,l,threads);
    if(m)(*e)->ReleaseStringUTFChars(e,model,m);if(p)(*e)->ReleaseStringUTFChars(e,pcm,p);if(o)(*e)->ReleaseStringUTFChars(e,out,o);if(l)(*e)->ReleaseStringUTFChars(e,lang,l);return rc;
}
JNIEXPORT void JNICALL Java_org_jwvd_portability_qa_WhisperNative_stop(JNIEnv* e,jclass c){(void)e;(void)c;jwvd_whisper_cancel();}
JNIEXPORT void JNICALL Java_org_jwvd_portability_qa_WhisperNative_reset(JNIEnv* e,jclass c){(void)e;(void)c;jwvd_whisper_reset();}
