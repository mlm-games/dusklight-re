package dev.twilitrealm.duskhost;

import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.system.ErrnoException;
import android.system.Os;
import android.util.Log;
import android.view.Display;
import android.hardware.Sensor;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.view.Surface;
import android.view.WindowInsets;
import java.util.ArrayList;
import org.libsdl.app.SDL;

public final class DuskCoreActivity extends DuskHostActivity {
    private static final int OPEN_FILE = 0x4453;
    private long pendingFileDialog;

    private static final int SDL_ORIENTATION_LANDSCAPE = 1;
    private static final int SDL_ORIENTATION_LANDSCAPE_FLIPPED = 2;
    private static final int SDL_ORIENTATION_PORTRAIT = 3;
    private static final int SDL_ORIENTATION_PORTRAIT_FLIPPED = 4;

    private static native void nativeOpenFileDialogResult(long callback, String[] locations);
    private static native void nativeSetSafeInsets(int left, int top, int right, int bottom);
    private static native void duskCoreSetSensorOrientation(int natural, int current);
    private static native void nativeSetPaused(int paused);
    private static native void nativeAudioPaused(int paused);
    private static native void nativeSensorSample(int sensor, float x, float y, float z);

    private static final int SENSOR_GYRO = 0;
    private static final int SENSOR_ACCEL = 1;

    private SensorManager sensorManager;
    private final SensorEventListener sensorListener = new SensorEventListener() {
        @Override
        public void onSensorChanged(android.hardware.SensorEvent event) {
            int sensor = SENSOR_GYRO;
            if (event.sensor.getType() == Sensor.TYPE_ACCELEROMETER) {
                sensor = SENSOR_ACCEL;
            } else if (event.sensor.getType() != Sensor.TYPE_GYROSCOPE) {
                return;
            }
            nativeSensorSample(sensor, event.values[0], event.values[1], event.values[2]);
        }

        @Override
        public void onAccuracyChanged(Sensor sensor, int accuracy) {
        }
    };

    private void updateSensorOrientation() {
        int rotation = getDisplay().getRotation();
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
        System.loadLibrary("dusk_core_bridge");
        // The activity's own native hooks live in the host library; NativeActivity
        // loads it, and loading it explicitly keeps the order deterministic.
        System.loadLibrary("main");
        SDL.setupJNI();
        SDL.initialize();
        SDL.setContext(this);
        try {
            Os.setenv("DUSK_SCREEN", "game", true);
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
        updateSensorOrientation();
        getWindow().getDecorView().post(this::updateSensorOrientation);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            getWindow().getDecorView().setOnApplyWindowInsetsListener((view, windowInsets) -> {
                Insets insets = windowInsets.getInsets(WindowInsets.Type.systemBars()
                        | WindowInsets.Type.systemGestures()
                        | WindowInsets.Type.mandatorySystemGestures()
                        | WindowInsets.Type.tappableElement()
                        | WindowInsets.Type.displayCutout());
                nativeSetSafeInsets(insets.left, insets.top, insets.right, insets.bottom);
                updateSensorOrientation();
                return view.onApplyWindowInsets(windowInsets);
            });
            getWindow().getDecorView().requestApplyInsets();
        }
    }

    public boolean showOpenFileDialog(long callback, boolean multiple) {
        runOnUiThread(() -> {
            pendingFileDialog = callback;
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                            | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
                    .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multiple)
                    .setType("*/*");
            try {
                startActivityForResult(intent, OPEN_FILE);
            } catch (ActivityNotFoundException error) {
                finishFileDialog(null);
            }
        });
        return true;
    }

    @Override
    public void onConfigurationChanged(android.content.res.Configuration config) {
        super.onConfigurationChanged(config);
        updateSensorOrientation();
    }

    @Override
    protected void onPause() {
        super.onPause();
        nativeSetPaused(1);
        nativeAudioPaused(1);
        stopSensors();
    }

    @Override
    protected void onResume() {
        super.onResume();
        nativeSetPaused(0);
        nativeAudioPaused(0);
        startSensors();
    }

    private void startSensors() {
        if (sensorManager == null) {
            sensorManager = (SensorManager) getSystemService(SENSOR_SERVICE);
        }
        if (sensorManager == null) {
            return;
        }
        for (int type : new int[] {Sensor.TYPE_GYROSCOPE, Sensor.TYPE_ACCELEROMETER}) {
            Sensor sensor = sensorManager.getDefaultSensor(type);
            if (sensor != null) {
                sensorManager.registerListener(sensorListener, sensor, SensorManager.SENSOR_DELAY_GAME);
            }
        }
    }

    private void stopSensors() {
        if (sensorManager != null) {
            sensorManager.unregisterListener(sensorListener);
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent intent) {
        if (request == OPEN_FILE) {
            finishFileDialog(result == RESULT_OK ? intent : null);
        } else {
            super.onActivityResult(request, result, intent);
        }
    }

    private void finishFileDialog(Intent intent) {
        long callback = pendingFileDialog;
        pendingFileDialog = 0;
        if (callback == 0) {
            return;
        }
        ArrayList<String> selections = new ArrayList<>();
        if (intent != null) {
            ClipData items = intent.getClipData();
            if (items != null) {
                for (int i = 0; i < items.getItemCount(); ++i) {
                    appendSelection(selections, items.getItemAt(i).getUri());
                }
            } else {
                appendSelection(selections, intent.getData());
            }
        }
        nativeOpenFileDialogResult(callback, selections.toArray(new String[0]));
    }

    private void appendSelection(ArrayList<String> selections, Uri uri) {
        if (uri == null) {
            return;
        }
        try {
            getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
            selections.add(uri.toString());
        } catch (SecurityException error) {
            Log.w("Dusklight", "Could not retain the selected file", error);
        }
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
