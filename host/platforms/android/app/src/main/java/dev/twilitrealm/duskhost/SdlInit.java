package dev.twilitrealm.duskhost;

public final class SdlInit {
    static {
        System.loadLibrary("dusklight_game");
    }

    public static native void setup();
}
