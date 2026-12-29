package com.habits.mobile;

import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.sqlite.SQLiteDatabase;

import java.io.File;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;
import java.util.TimeZone;
import java.util.UUID;

/**
 * Minimal direct-SQLite helper for notification and widget actions. This lets
 * the user complete/snooze/skip a habit from the notification shade or home
 * screen widget while the Rust UI process is not running. It writes exactly
 * the same tables/columns the Rust repository reads (schema v8), inside one
 * transaction, so the next time the UI opens it sees the change immediately.
 */
final class HabitsDb {
    private HabitsDb() {}

    static File dbFile(Context context) {
        return new File(new File(context.getFilesDir(), "Habits"), "habits.sqlite");
    }

    private static String nowUtc() {
        SimpleDateFormat format = new SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", Locale.US);
        format.setTimeZone(TimeZone.getTimeZone("UTC"));
        return format.format(new Date());
    }

    static String today(Context context) {
        return new SimpleDateFormat("yyyy-MM-dd", Locale.US).format(new Date());
    }

    static boolean isFinished(Context context, String habitId, String date) {
        File file = dbFile(context);
        if (!file.exists() || habitId == null || habitId.isEmpty()) return false;
        SQLiteDatabase db = null;
        Cursor cursor = null;
        try {
            db = SQLiteDatabase.openDatabase(file.getAbsolutePath(), null, SQLiteDatabase.OPEN_READONLY);
            cursor = db.query("habit_entries", new String[] {"completed", "skipped"},
                    "habit_id = ? AND entry_date = ?", new String[] {habitId, date},
                    null, null, null, "1");
            if (cursor.moveToFirst()) {
                return cursor.getInt(0) != 0 || cursor.getInt(1) != 0;
            }
        } catch (Throwable ignored) {
            return false;
        } finally {
            if (cursor != null) cursor.close();
            if (db != null) db.close();
        }
        return false;
    }

    /** mode: complete, add1, skip, toggle, lapse. */
    static boolean apply(Context context, String habitId, String date, String mode) {
        File file = dbFile(context);
        if (!file.exists() || habitId == null || habitId.isEmpty()) return false;
        if (date == null || date.isEmpty()) date = today(context);
        SQLiteDatabase db = null;
        Cursor cursor = null;
        try {
            db = SQLiteDatabase.openDatabase(file.getAbsolutePath(), null, SQLiteDatabase.OPEN_READWRITE);
            db.beginTransaction();
            try {
                double target = 1.0;
                boolean negative = false;
                cursor = db.query("habits", new String[] {"target", "negative"},
                        "id = ?", new String[] {habitId}, null, null, null, "1");
                if (!cursor.moveToFirst()) {
                    return false;
                }
                target = cursor.getDouble(0);
                negative = cursor.getInt(1) != 0;
                cursor.close();
                cursor = null;

                String existingId = null;
                double existingAmount = 0;
                boolean existingCompleted = false;
                boolean existingSkipped = false;
                cursor = db.query("habit_entries",
                        new String[] {"id", "amount", "completed", "skipped"},
                        "habit_id = ? AND entry_date = ?", new String[] {habitId, date},
                        null, null, null, "1");
                if (cursor.moveToFirst()) {
                    existingId = cursor.getString(0);
                    existingAmount = cursor.getDouble(1);
                    existingCompleted = cursor.getInt(2) != 0;
                    existingSkipped = cursor.getInt(3) != 0;
                }
                cursor.close();
                cursor = null;

                if ("toggle".equals(mode)) {
                    if (existingId != null && (existingCompleted || existingSkipped)) {
                        db.delete("habit_entries", "habit_id = ? AND entry_date = ?",
                                new String[] {habitId, date});
                        db.setTransactionSuccessful();
                        return true;
                    }
                    mode = "complete";
                }

                double amount;
                int completed;
                int skipped = 0;
                String note = "";
                if ("skip".equals(mode)) {
                    amount = 0.0;
                    completed = 0;
                    skipped = 1;
                    note = "Пропущено из уведомления";
                } else if ("lapse".equals(mode)) {
                    amount = Math.max(1.0, existingAmount + 1.0);
                    completed = 0;
                } else if ("add1".equals(mode)) {
                    amount = existingAmount + 1.0;
                    completed = negative ? 0 : (amount >= target ? 1 : 0);
                } else {
                    amount = negative ? 0.0 : target;
                    completed = 1;
                }

                String now = nowUtc();
                double snapshot = negative ? 1.0 : Math.max(0.0001, target);
                ContentValues values = new ContentValues();
                values.put("habit_id", habitId);
                values.put("entry_date", date);
                values.put("amount", amount);
                values.put("target_snapshot", snapshot);
                values.put("completed", completed);
                values.put("skipped", skipped);
                values.put("note", note);
                values.put("logged_at", now);
                values.put("updated_at", now);
                if (existingId == null) {
                    values.put("id", UUID.randomUUID().toString());
                    values.put("events_json", "[]");
                    long row = db.insertOrThrow("habit_entries", null, values);
                    if (row < 0) return false;
                } else {
                    int rows = db.update("habit_entries", values, "id = ?", new String[] {existingId});
                    if (rows <= 0) return false;
                }
                db.setTransactionSuccessful();
                return true;
            } finally {
                if (cursor != null) cursor.close();
                db.endTransaction();
            }
        } catch (Throwable ignored) {
            return false;
        } finally {
            if (db != null) db.close();
        }
    }
}
