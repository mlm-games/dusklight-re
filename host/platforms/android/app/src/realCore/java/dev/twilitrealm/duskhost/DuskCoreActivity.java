package dev.twilitrealm.duskhost;

import android.database.Cursor;
import android.hardware.input.InputManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.OpenableColumns;
import android.system.ErrnoException;
import android.system.Os;
import android.util.Log;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.Surface;
import org.libsdl.app.SDL;
import rust.rlobkit.RlobKitMainActivity;

public final class DuskCoreActivity extends RlobKitMainActivity implements InputManager.InputDeviceListener {
    private static final int SDL_ORIENTATION_LANDSCAPE = 1;
    private static final int SDL_ORIENTATION_LANDSCAPE_FLIPPED = 2;
    private static final int SDL_ORIENTATION_PORTRAIT = 3;
    private static final int SDL_ORIENTATION_PORTRAIT_FLIPPED = 4;

    private static native void duskCoreSetSensorOrientation(int natural, int current);
    private static native void nativeSetPaused(int paused);
    private static native void nativeGamepad(int id, String name, String descriptor,
            int vendor, int product, int axes);
    private InputManager inputManager;

    private void updateSensorOrientation() {
        int rotation = getWindowManager().getDefaultDisplay().getRotation();
        boolean appLandscape = getResources().getConfiguration().orientation
                == android.content.res.Configuration.ORIENTATION_LANDSCAPE;
        boolean naturalLandscape =
                ((rotation == Surface.ROTATION_0 || rotation == Surface.ROTATION_180)
                        && appLandscape)
                || ((rotation == Surface.ROTATION_90 || rotation == Surface.ROTATION_270)
                        && !appLandscape);
        int natural = naturalLandscape ? SDL_ORIENTATION_LANDSCAPE : SDL_ORIENTATION_PORTRAIT;
        int rotationDegrees = rotation * 90;
        int adjusted = rotationDegrees + (naturalLandscape ? 90 : 0);
        int current;
        switch (adjusted % 360) {
            case 90:
                current = SDL_ORIENTATION_LANDSCAPE;
                break;
            case 180:
                current = SDL_ORIENTATION_PORTRAIT_FLIPPED;
                break;
            case 270:
                current = SDL_ORIENTATION_LANDSCAPE_FLIPPED;
                break;
            default:
                current = SDL_ORIENTATION_PORTRAIT;
                break;
        }
        duskCoreSetSensorOrientation(naturalToQuarters(natural), currentToQuarters(current));
    }

    private static int naturalToQuarters(int orientation) {
        return orientation == SDL_ORIENTATION_LANDSCAPE ? 1 : 0;
    }

    private static int currentToQuarters(int orientation) {
        switch (orientation) {
            case SDL_ORIENTATION_LANDSCAPE:
                return 1;
            case SDL_ORIENTATION_PORTRAIT_FLIPPED:
                return 2;
            case SDL_ORIENTATION_LANDSCAPE_FLIPPED:
                return 3;
            default:
                return 0;
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        System.loadLibrary("main");
        System.loadLibrary("dusklight_game");
        SDL.setupJNI();
        SDL.initialize();
        SDL.setContext(this);
        try {
            Os.setenv("DUSK_HOST_DISPLAY_SCALE",
                    Float.toString(getResources().getDisplayMetrics().density), true);
            String disc = getIntent() == null ? null
                    : getIntent().getStringExtra("dusk_disc_path");
            if (disc != null && !disc.isEmpty()) {
                Os.setenv("DUSK_DISC_PATH", disc, true);
            }
        } catch (ErrnoException error) {
            throw new IllegalStateException(error);
        }
        super.onCreate(state);
        inputManager = getSystemService(InputManager.class);
        updateSensorOrientation();
        getWindow().getDecorView().post(this::updateSensorOrientation);
    }

    @Override
    public void onConfigurationChanged(android.content.res.Configuration config) {
        super.onConfigurationChanged(config);
        updateSensorOrientation();
    }

    @Override
    public void onInputDeviceAdded(int id) {
        InputDevice d = inputManager.getInputDevice(id);
        if (d == null || d.isVirtual() || (!d.supportsSource(InputDevice.SOURCE_JOYSTICK)
                && !d.supportsSource(InputDevice.SOURCE_GAMEPAD))) {
            onInputDeviceRemoved(id);
            return;
        }
        int axes = 0;
        if (d.getMotionRange(MotionEvent.AXIS_Z) == null
                && d.getMotionRange(MotionEvent.AXIS_RX) != null) axes |= 1;
        if (d.getMotionRange(MotionEvent.AXIS_LTRIGGER) != null
                || d.getMotionRange(MotionEvent.AXIS_BRAKE) != null) axes |= 2;
        if (d.getMotionRange(MotionEvent.AXIS_RTRIGGER) != null
                || d.getMotionRange(MotionEvent.AXIS_GAS) != null) axes |= 4;
        nativeGamepad(id, d.getName(), d.getDescriptor(), d.getVendorId(), d.getProductId(), axes);
    }

    @Override
    public void onInputDeviceChanged(int id) {
        onInputDeviceAdded(id);
    }

    @Override
    public void onInputDeviceRemoved(int id) {
        nativeGamepad(id, null, null, 0, 0, 0);
    }

    public boolean rumbleController(int id, int amplitude, int duration) {
        InputDevice device = inputManager.getInputDevice(id);
        if (device == null) return false;
        Vibrator vibrator = Build.VERSION.SDK_INT >= 31
                ? device.getVibratorManager().getDefaultVibrator() : device.getVibrator();
        if (!vibrator.hasVibrator()) return false;
        if (amplitude == 0 || duration == 0) vibrator.cancel();
        else vibrator.vibrate(VibrationEffect.createOneShot(duration, amplitude));
        return true;
    }

    @Override
    protected void onPause() {
        inputManager.unregisterInputDeviceListener(this);
        nativeSetPaused(1);
        super.onPause();
    }

    @Override
    protected void onResume() {
        super.onResume();
        inputManager.registerInputDeviceListener(this, null);
        for (int id : inputManager.getInputDeviceIds()) onInputDeviceAdded(id);
        nativeSetPaused(0);
    }

    public String getDisplayNameForUri(String location) {
        try (Cursor cursor = getContentResolver().query(Uri.parse(location),
                new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            return cursor != null && cursor.moveToFirst() ? cursor.getString(0) : null;
        } catch (SecurityException | IllegalArgumentException error) {
            return null;
        }
    }

    public boolean checkUri(String location) {
        return getDisplayNameForUri(location) != null;
    }

    public int openUriFileDescriptor(String location, String mode) {
        if (location == null || location.isEmpty() || mode == null) {
            return -1;
        }
        try {
            android.os.ParcelFileDescriptor descriptor =
                    getContentResolver().openFileDescriptor(android.net.Uri.parse(location), mode);
            return descriptor != null ? descriptor.detachFd() : -1;
        } catch (Exception error) {
            Log.w("Dusklight", "Unable to open document " + location, error);
            return -1;
        }
    }
}
