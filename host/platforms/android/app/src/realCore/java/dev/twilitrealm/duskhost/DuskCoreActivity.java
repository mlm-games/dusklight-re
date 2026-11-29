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
import android.view.WindowInsets;
import java.util.ArrayList;
import org.libsdl.app.SDL;

public final class DuskCoreActivity extends DuskHostActivity {
    private static final int OPEN_FILE = 0x4453;
    private long pendingFileDialog;

    private static native void nativeOpenFileDialogResult(long callback, String[] locations);
    private static native void nativeSetSafeInsets(int left, int top, int right, int bottom);

    @Override
    protected void onCreate(Bundle state) {
        System.loadLibrary("dusk_core_bridge");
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
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            getWindow().getDecorView().setOnApplyWindowInsetsListener((view, windowInsets) -> {
                Insets insets = windowInsets.getInsets(WindowInsets.Type.systemBars()
                        | WindowInsets.Type.systemGestures()
                        | WindowInsets.Type.mandatorySystemGestures()
                        | WindowInsets.Type.tappableElement()
                        | WindowInsets.Type.displayCutout());
                nativeSetSafeInsets(insets.left, insets.top, insets.right, insets.bottom);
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
