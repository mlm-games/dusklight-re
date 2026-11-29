package dev.twilitrealm.dusk;

final class DuskBridge {
    static native void requestPanel(int panel);

    static void requestPrelaunchPanel(int index) {
        if (index == 0 || index == 1) {
            requestPanel(index);
        }
    }
}
