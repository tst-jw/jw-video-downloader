package org.jwvd.portability.qa;
final class WhisperNative {
    static final boolean available;
    static { boolean ok=false;try{System.loadLibrary("jwvd_whisper");ok=true;}catch(UnsatisfiedLinkError e){}available=ok; }
    static native int transcribe(String model,String pcm,String output,String lang,int threads);
    static native void stop();
    static native void reset();
}
