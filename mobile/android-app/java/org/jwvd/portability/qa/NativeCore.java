package org.jwvd.portability.qa;
public final class NativeCore {
    static { System.loadLibrary("jwvd_core"); }
    private NativeCore() {}
    public static native byte[] vttToSrt(byte[] input);
    public static native byte[] md5(byte[] input);
}
