package com.habits.mobile;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;

/** Small invisible activity hosting Storage Access Framework pickers. */
public class FilePickerActivity extends Activity {
    private static final int REQ_OPEN = 4101;
    private static final int REQ_SAVE = 4102;
    private String mode;
    private String targetDir;
    private String sourcePath;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        Intent intent = getIntent();
        mode = intent == null ? "open" : intent.getStringExtra("mode");
        if ("save".equals(mode)) {
            sourcePath = intent.getStringExtra("source");
            String name = intent.getStringExtra("name");
            if (name == null || name.isEmpty()) name = "habits-export.json";
            Intent picker = new Intent(Intent.ACTION_CREATE_DOCUMENT);
            picker.addCategory(Intent.CATEGORY_OPENABLE);
            picker.setType("application/octet-stream");
            picker.putExtra(Intent.EXTRA_TITLE, name);
            try {
                startActivityForResult(picker, REQ_SAVE);
            } catch (Throwable error) {
                HabitsBridge.writePickerResult(this, "ERROR\n" + error.getMessage());
                finish();
            }
        } else {
            targetDir = intent == null ? "" : intent.getStringExtra("targetDir");
            Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            picker.addCategory(Intent.CATEGORY_OPENABLE);
            picker.setType("*/*");
            picker.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {
                    "application/json", "text/csv", "text/comma-separated-values",
                    "text/plain", "application/octet-stream"
            });
            try {
                startActivityForResult(picker, REQ_OPEN);
            } catch (Throwable error) {
                HabitsBridge.writePickerResult(this, "ERROR\n" + error.getMessage());
                finish();
            }
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            HabitsBridge.writePickerResult(this, "CANCEL");
            finish();
            return;
        }
        Uri uri = data.getData();
        if (requestCode == REQ_OPEN) {
            String copied = HabitsBridge.copyUriToDirectory(this, uri, targetDir);
            if (copied == null || copied.isEmpty()) {
                HabitsBridge.writePickerResult(this, "ERROR\nНе удалось скопировать файл");
            } else {
                HabitsBridge.writePickerResult(this, "OK\n" + copied);
            }
        } else if (requestCode == REQ_SAVE) {
            boolean ok = HabitsBridge.copyFileToUri(this, uri, sourcePath);
            if (ok) {
                HabitsBridge.writePickerResult(this, "SAVED\n" + uri.toString());
            } else {
                HabitsBridge.writePickerResult(this, "ERROR\nНе удалось сохранить файл");
            }
        }
        finish();
    }
}
