package dev.twilitrealm.duskhost;

public final class SdlInit {
    static {
        System.loadLibrary("dusk_core_bridge");
    }

    public static native void setup();
}
