#include <jni.h>
#include <stdlib.h>
#include <stdint.h>
#include "../jwvd_core.h"

typedef intptr_t (*operation)(const uint8_t *, size_t, uint8_t *, size_t);
static jbyteArray fail(JNIEnv *env, const char *name, const char *message) {
    jclass cls = (*env)->FindClass(env, name);
    if (cls) (*env)->ThrowNew(env, cls, message);
    return NULL;
}
static jbyteArray invoke(JNIEnv *env, jbyteArray arr, operation op) {
    if (!arr) return fail(env, "java/lang/IllegalArgumentException", "Entrée absente");
    jsize len = (*env)->GetArrayLength(env, arr);
    if (len < 0 || len > 64*1024*1024) return fail(env, "java/lang/IllegalArgumentException", "Entrée trop volumineuse");
    uint8_t *input = malloc(len ? (size_t)len : 1);
    if (!input) return fail(env, "java/lang/OutOfMemoryError", "Mémoire insuffisante");
    if (len) (*env)->GetByteArrayRegion(env, arr, 0, len, (jbyte *)input);
    if ((*env)->ExceptionCheck(env)) { free(input); return NULL; }
    intptr_t need = op(input, (size_t)len, NULL, 0);
    if (need < 0 || need > 128*1024*1024) { free(input); return fail(env, "java/lang/IllegalArgumentException", "Données non valides"); }
    uint8_t *output = malloc(need ? (size_t)need : 1);
    if (!output) { free(input); return fail(env, "java/lang/OutOfMemoryError", "Mémoire insuffisante"); }
    intptr_t done = op(input, (size_t)len, output, (size_t)need);
    free(input);
    if (done != need) { free(output); return fail(env, "java/lang/IllegalStateException", "Résultat inattendu"); }
    jbyteArray result = (*env)->NewByteArray(env, (jsize)need);
    if (result && need) (*env)->SetByteArrayRegion(env, result, 0, (jsize)need, (const jbyte *)output);
    free(output);
    return result;
}
JNIEXPORT jbyteArray JNICALL Java_org_jwvd_portability_qa_NativeCore_vttToSrt(JNIEnv *e, jclass c, jbyteArray a) { (void)c; return invoke(e, a, jwvd_vtt_to_srt); }
JNIEXPORT jbyteArray JNICALL Java_org_jwvd_portability_qa_NativeCore_md5(JNIEnv *e, jclass c, jbyteArray a) { (void)c; return invoke(e, a, jwvd_md5_bytes); }
