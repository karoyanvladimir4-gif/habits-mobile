package com.habits.mobile;

import android.app.Activity;
import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.media.AudioManager;
import android.media.ToneGenerator;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.util.Base64;
import android.view.HapticFeedbackConstants;
import android.view.WindowManager;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;

/**
 * Bridge between the Rust/Slint NativeActivity and the thin Android layer.
 * All methods are static and called from Rust over JNI (or from receivers).
 */
public final class HabitsBridge {
    public static final String PREFS = "habits_native";
    public static final String CHANNEL_REMINDERS = "habits_reminders";
    public static final String CHANNEL_TIMER = "habits_timer";
    public static final String CHANNEL_EVENTS = "habits_events";
    public static final String PROVIDER_AUTHORITY = "com.habits.mobile.files";
    public static final int REQ_NOTIFICATIONS = 7301;

    private static Activity sActivity;
    private static Context sContext;

    private HabitsBridge() {}

    public static synchronized void configure(Activity activity) {
        sActivity = activity;
        sContext = activity.getApplicationContext();
        ensureChannels(sContext);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            try {
                sActivity.requestPermissions(
                        new String[] {android.Manifest.permission.POST_NOTIFICATIONS}, REQ_NOTIFICATIONS);
            } catch (Throwable ignored) {}
        }
    }

    public static Context context(Context fallback) {
        if (sContext != null) return sContext;
        return fallback != null ? fallback.getApplicationContext() : null;
    }

    public static SharedPreferences prefs(Context context) {
        Context ctx = context(context);
        return ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    public static void ensureChannels(Context context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return;
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null) return;
        NotificationChannel reminders = new NotificationChannel(
                CHANNEL_REMINDERS, "Напоминания", NotificationManager.IMPORTANCE_HIGH);
        reminders.setDescription("Напоминания о привычках, сне и целях");
        reminders.enableVibration(true);
        manager.createNotificationChannel(reminders);

        NotificationChannel timer = new NotificationChannel(
                CHANNEL_TIMER, "Таймер фокуса", NotificationManager.IMPORTANCE_LOW);
        timer.setDescription("Постоянное уведомление с ходом таймера");
        timer.setShowBadge(false);
        manager.createNotificationChannel(timer);

        NotificationChannel events = new NotificationChannel(
                CHANNEL_EVENTS, "События", NotificationManager.IMPORTANCE_DEFAULT);
        events.setDescription("Достижения и служебные сообщения");
        manager.createNotificationChannel(events);
    }

    public static boolean hasNotificationPermission() {
        Context ctx = sContext;
        if (ctx == null) return false;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            return ctx.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                    == PackageManager.PERMISSION_GRANTED;
        }
        return true;
    }

    public static boolean notificationsEnabled() {
        Context ctx = sContext;
        if (ctx == null) return false;
        NotificationManager manager = ctx.getSystemService(NotificationManager.class);
        return manager != null && manager.areNotificationsEnabled();
    }

    public static void requestNotificationPermission() {
        Activity activity = sActivity;
        if (activity == null) return;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !hasNotificationPermission()) {
            activity.runOnUiThread(() -> {
                try {
                    activity.requestPermissions(
                            new String[] {android.Manifest.permission.POST_NOTIFICATIONS},
                            REQ_NOTIFICATIONS);
                } catch (Throwable ignored) {}
            });
        }
    }

    public static void openNotificationSettings() {
        Context ctx = sContext;
        if (ctx == null) return;
        try {
            Intent intent = new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS);
            intent.putExtra(Settings.EXTRA_APP_PACKAGE, ctx.getPackageName());
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            ctx.startActivity(intent);
        } catch (Throwable ignored) {}
    }

    private static PendingIntent reminderIntent(Context ctx, JSONObject item) {
        Intent intent = new Intent(ctx, ReminderReceiver.class);
        intent.setAction("com.habits.mobile.action.REMINDER");
        intent.putExtra("code", item.optInt("code", 0));
        intent.putExtra("id", item.optString("id", "reminder"));
        intent.putExtra("title", item.optString("title", "Напоминание"));
        intent.putExtra("body", item.optString("body", ""));
        intent.putExtra("habitId", item.optString("habitId", ""));
        intent.putExtra("date", item.optString("date", ""));
        intent.putExtra("key", item.optString("key", ""));
        intent.putExtra("actions", item.optBoolean("actions", false));
        intent.putExtra("channel", item.optString("channel", CHANNEL_REMINDERS));
        int flags = PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE;
        return PendingIntent.getBroadcast(ctx, item.optInt("code", 0), intent, flags);
    }

    /** Replaces the whole native alarm schedule with the JSON array from Rust. */
    public static void scheduleReminders(String json) {
        Context ctx = sContext;
        if (ctx == null) return;
        SharedPreferences prefs = prefs(ctx);
        AlarmManager alarms = ctx.getSystemService(AlarmManager.class);

        // Cancel the previously scheduled set first.
        String previous = prefs.getString("reminders_json", "");
        if (alarms != null && !previous.isEmpty()) {
            try {
                JSONArray old = new JSONArray(previous);
                for (int i = 0; i < old.length(); i++) {
                    JSONObject item = old.optJSONObject(i);
                    if (item != null) {
                        alarms.cancel(reminderIntent(ctx, item));
                    }
                }
            } catch (Throwable ignored) {}
        }
        prefs.edit().putString("reminders_json", json == null ? "[]" : json).apply();
        scheduleFromPrefs(ctx, json == null ? "[]" : json);
    }

    /** Used after reboot / time change / package update by BootReceiver. */
    public static void rescheduleFromPrefs(Context ctx) {
        String json = prefs(ctx).getString("reminders_json", "[]");
        scheduleFromPrefs(ctx, json);
    }

    private static void scheduleFromPrefs(Context ctx, String json) {
        AlarmManager alarms = ctx.getSystemService(AlarmManager.class);
        if (alarms == null) return;
        boolean exact = true;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            exact = alarms.canScheduleExactAlarms();
        }
        long now = System.currentTimeMillis();
        try {
            JSONArray array = new JSONArray(json);
            for (int i = 0; i < array.length(); i++) {
                JSONObject item = array.optJSONObject(i);
                if (item == null) continue;
                long at = item.optLong("at", 0);
                if (at <= now + 500) continue;
                PendingIntent pi = reminderIntent(ctx, item);
                try {
                    if (exact) {
                        alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi);
                    } else {
                        alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi);
                    }
                } catch (SecurityException denied) {
                    alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi);
                }
            }
        } catch (Throwable ignored) {}
    }

    public static void showEventNotification(String id, String title, String body) {
        Context ctx = sContext;
        if (ctx == null) return;
        ensureChannels(ctx);
        int code = id == null ? 1 : id.hashCode();
        int icon = R.drawable.ic_notification;
        Intent launch = ctx.getPackageManager().getLaunchIntentForPackage(ctx.getPackageName());
        PendingIntent content = null;
        if (launch != null) {
            launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
            content = PendingIntent.getActivity(ctx, 1, launch,
                    PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        }
        Notification.Builder builder = new Notification.Builder(ctx, CHANNEL_EVENTS)
                .setSmallIcon(icon)
                .setContentTitle(title == null ? "" : title)
                .setContentText(body == null ? "" : body)
                .setStyle(new Notification.BigTextStyle().bigText(body == null ? "" : body))
                .setAutoCancel(true);
        if (content != null) builder.setContentIntent(content);
        NotificationManager manager = ctx.getSystemService(NotificationManager.class);
        if (manager != null) manager.notify(code, builder.build());
    }

    public static void startFocusTimer(String activity, String phase, long startedAt, long endsAt, boolean pomodoro) {
        Context ctx = sContext;
        if (ctx == null) return;
        Intent intent = new Intent(ctx, TimerService.class);
        intent.setAction(TimerService.ACTION_START);
        intent.putExtra("activity", activity == null ? "" : activity);
        intent.putExtra("phase", phase == null ? "work" : phase);
        intent.putExtra("startedAt", startedAt);
        intent.putExtra("endsAt", endsAt);
        intent.putExtra("pomodoro", pomodoro);
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.startForegroundService(intent);
            } else {
                ctx.startService(intent);
            }
        } catch (Throwable ignored) {}
    }

    public static void stopFocusTimer() {
        Context ctx = sContext;
        if (ctx == null) return;
        try {
            Intent intent = new Intent(ctx, TimerService.class);
            intent.setAction(TimerService.ACTION_STOP);
            ctx.startService(intent);
        } catch (Throwable ignored) {}
    }

    public static void setSecureScreen(boolean secure) {
        Activity activity = sActivity;
        if (activity == null) return;
        activity.runOnUiThread(() -> {
            try {
                if (secure) {
                    activity.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
                } else {
                    activity.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
                }
            } catch (Throwable ignored) {}
        });
    }

    public static void setKeepScreenOn(boolean on) {
        Activity activity = sActivity;
        if (activity == null) return;
        activity.runOnUiThread(() -> {
            try {
                activity.getWindow().getDecorView().setKeepScreenOn(on);
            } catch (Throwable ignored) {}
        });
    }

    public static void haptic(boolean strong) {
        Activity activity = sActivity;
        if (activity == null) return;
        activity.runOnUiThread(() -> {
            try {
                int effect = strong
                        ? HapticFeedbackConstants.LONG_PRESS
                        : HapticFeedbackConstants.KEYBOARD_TAP;
                activity.getWindow().getDecorView().performHapticFeedback(effect);
            } catch (Throwable ignored) {}
        });
    }

    public static void playTone(boolean success) {
        Context ctx = sContext;
        if (ctx == null) return;
        try {
            AudioManager audio = ctx.getSystemService(AudioManager.class);
            if (audio != null && audio.getRingerMode() == AudioManager.RINGER_MODE_SILENT) return;
            ToneGenerator tone = new ToneGenerator(AudioManager.STREAM_NOTIFICATION, 70);
            tone.startTone(success ? ToneGenerator.TONE_PROP_ACK : ToneGenerator.TONE_PROP_BEEP, 180);
        } catch (Throwable ignored) {}
    }

    public static void openImportPicker(String targetDirectory) {
        Activity activity = sActivity;
        if (activity == null) return;
        Intent intent = new Intent(activity, FilePickerActivity.class);
        intent.putExtra("mode", "open");
        intent.putExtra("targetDir", targetDirectory == null ? "" : targetDirectory);
        activity.startActivity(intent);
    }

    public static void saveExportFile(String sourcePath, String suggestedName) {
        Activity activity = sActivity;
        if (activity == null || sourcePath == null) return;
        Intent intent = new Intent(activity, FilePickerActivity.class);
        intent.putExtra("mode", "save");
        intent.putExtra("source", sourcePath);
        intent.putExtra("name", suggestedName == null ? "habits-export.json" : suggestedName);
        activity.startActivity(intent);
    }

    public static String consumePickerResult() {
        Context ctx = sContext;
        if (ctx == null) return "";
        File result = new File(new File(ctx.getFilesDir(), "Habits"), "picker_result.txt");
        if (!result.exists()) return "";
        try {
            byte[] bytes = java.nio.file.Files.readAllBytes(result.toPath());
            result.delete();
            return new String(bytes, StandardCharsets.UTF_8);
        } catch (Throwable ignored) {
            result.delete();
            return "";
        }
    }

    public static String consumePendingActions() {
        Context ctx = sContext;
        if (ctx == null) return "";
        File actions = new File(new File(ctx.getFilesDir(), "Habits"), "pending_actions.jsonl");
        if (!actions.exists()) return "";
        try {
            byte[] bytes = java.nio.file.Files.readAllBytes(actions.toPath());
            actions.delete();
            return new String(bytes, StandardCharsets.UTF_8);
        } catch (Throwable ignored) {
            return "";
        }
    }

    public static void shareFile(String path, String mime, String title) {
        Context ctx = sContext;
        if (ctx == null || path == null) return;
        File file = new File(path);
        if (!file.exists()) return;
        try {
            String encoded = Base64.encodeToString(
                    file.getAbsolutePath().getBytes(StandardCharsets.UTF_8),
                    Base64.URL_SAFE | Base64.NO_WRAP | Base64.NO_PADDING);
            Uri uri = Uri.parse("content://" + PROVIDER_AUTHORITY + "/f/" + encoded);
            Intent send = new Intent(Intent.ACTION_SEND);
            send.setType(mime == null || mime.isEmpty() ? "application/octet-stream" : mime);
            send.putExtra(Intent.EXTRA_STREAM, uri);
            send.putExtra(Intent.EXTRA_SUBJECT, title == null ? "Habits" : title);
            send.setClipData(ClipData.newRawUri("Habits export", uri));
            send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            Intent chooser = Intent.createChooser(send, title == null ? "Поделиться" : title);
            Activity activity = sActivity;
            if (activity != null) {
                activity.startActivity(chooser);
            } else {
                chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                ctx.startActivity(chooser);
            }
        } catch (Throwable ignored) {}
    }

    public static void setWidgetData(String json, String smallJson) {
        Context ctx = sContext;
        if (ctx == null) return;
        prefs(ctx).edit()
                .putString("widget_json", json == null ? "[]" : json)
                .putString("widget_small_json", smallJson == null ? "" : smallJson)
                .putString("widget_date", HabitsDb.today(ctx))
                .apply();
        WidgetProvider.updateAll(ctx);
        SmallWidgetProvider.updateAll(ctx);
    }

    public static void updateWidgets() {
        Context ctx = sContext;
        if (ctx == null) return;
        WidgetProvider.updateAll(ctx);
        SmallWidgetProvider.updateAll(ctx);
    }

    static void appendPendingAction(Context ctx, String line) {
        try {
            File dir = new File(ctx.getFilesDir(), "Habits");
            if (!dir.exists()) dir.mkdirs();
            File file = new File(dir, "pending_actions.jsonl");
            FileOutputStream out = new FileOutputStream(file, true);
            out.write((line + "\n").getBytes(StandardCharsets.UTF_8));
            out.close();
        } catch (Throwable ignored) {}
    }

    public static void writePickerResult(Context ctx, String text) {
        try {
            File dir = new File(ctx.getFilesDir(), "Habits");
            if (!dir.exists()) dir.mkdirs();
            File file = new File(dir, "picker_result.txt");
            File tmp = new File(dir, "picker_result.tmp");
            FileOutputStream out = new FileOutputStream(tmp);
            out.write(text.getBytes(StandardCharsets.UTF_8));
            out.close();
            if (!tmp.renameTo(file)) {
                java.nio.file.Files.write(file.toPath(), text.getBytes(StandardCharsets.UTF_8));
                tmp.delete();
            }
        } catch (Throwable ignored) {}
    }

    public static String copyUriToDirectory(Context ctx, Uri uri, String targetDir) {
        try {
            File dir = new File(targetDir);
            if (!dir.exists()) dir.mkdirs();
            String name = "imported-file";
            try (android.database.Cursor cursor = ctx.getContentResolver().query(
                    uri, new String[] {android.provider.OpenableColumns.DISPLAY_NAME},
                    null, null, null)) {
                if (cursor != null && cursor.moveToFirst()) {
                    String candidate = cursor.getString(0);
                    if (candidate != null && !candidate.isEmpty()) name = candidate;
                }
            }
            name = name.replaceAll("[\\\\/:*?\"<>|]", "_");
            File destination = new File(dir, name);
            try (InputStream in = ctx.getContentResolver().openInputStream(uri);
                 FileOutputStream out = new FileOutputStream(destination)) {
                if (in == null) return "";
                byte[] buffer = new byte[64 * 1024];
                int read;
                long total = 0;
                while ((read = in.read(buffer)) != -1) {
                    total += read;
                    if (total > 64L * 1024L * 1024L) return "";
                    out.write(buffer, 0, read);
                }
            }
            return destination.getAbsolutePath();
        } catch (Throwable ignored) {
            return "";
        }
    }

    public static boolean copyFileToUri(Context ctx, Uri uri, String sourcePath) {
        try {
            File source = new File(sourcePath);
            try (InputStream in = new java.io.FileInputStream(source);
                 java.io.OutputStream out = ctx.getContentResolver().openOutputStream(uri)) {
                if (out == null) return false;
                byte[] buffer = new byte[64 * 1024];
                int read;
                while ((read = in.read(buffer)) != -1) {
                    out.write(buffer, 0, read);
                }
                out.flush();
            }
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }
}
