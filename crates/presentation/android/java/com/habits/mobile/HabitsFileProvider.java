package com.habits.mobile;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.util.Base64;

import java.io.File;
import java.io.FileNotFoundException;
import java.nio.charset.StandardCharsets;

/** Tiny read-only content provider for sharing exported files on Android 7+. */
public class HabitsFileProvider extends ContentProvider {
    @Override
    public boolean onCreate() {
        return true;
    }

    private File resolve(Uri uri) throws FileNotFoundException {
        String encoded = uri.getLastPathSegment();
        if (encoded == null) throw new FileNotFoundException("empty");
        try {
            String decoded = new String(
                    Base64.decode(encoded, Base64.URL_SAFE | Base64.NO_WRAP | Base64.NO_PADDING),
                    StandardCharsets.UTF_8);
            File file = new File(decoded).getCanonicalFile();
            String root = getContext().getFilesDir().getCanonicalPath();
            String external = getContext().getExternalFilesDir(null) != null
                    ? getContext().getExternalFilesDir(null).getCanonicalPath() : root;
            if (!file.getPath().startsWith(root + File.separator)
                    && !file.getPath().startsWith(external + File.separator)) {
                throw new FileNotFoundException("outside allowed directories");
            }
            if (!file.exists()) throw new FileNotFoundException("not found");
            return file;
        } catch (FileNotFoundException error) {
            throw error;
        } catch (Throwable error) {
            throw new FileNotFoundException(error.toString());
        }
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        File file = resolve(uri);
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public String getType(Uri uri) {
        String name = uri.getLastPathSegment();
        if (name == null) return "application/octet-stream";
        if (name.toLowerCase().endsWith(".json")) return "application/json";
        if (name.toLowerCase().endsWith(".csv")) return "text/csv";
        if (name.toLowerCase().endsWith(".ics")) return "text/calendar";
        if (name.toLowerCase().endsWith(".md")) return "text/markdown";
        if (name.toLowerCase().endsWith(".png")) return "image/png";
        if (name.toLowerCase().endsWith(".pdf")) return "application/pdf";
        if (name.toLowerCase().endsWith(".hbk")) return "application/octet-stream";
        return "application/octet-stream";
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection,
                        String[] selectionArgs, String sortOrder) {
        try {
            File file = resolve(uri);
            MatrixCursor cursor = new MatrixCursor(new String[] {
                    OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE
            });
            cursor.addRow(new Object[] {file.getName(), file.length()});
            return cursor;
        } catch (Throwable error) {
            return null;
        }
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        return 0;
    }
}
