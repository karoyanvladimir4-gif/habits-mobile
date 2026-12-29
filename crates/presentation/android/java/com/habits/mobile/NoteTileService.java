package com.habits.mobile;

import android.content.Intent;
import android.service.quicksettings.TileService;

import org.json.JSONObject;

/** Quick-settings tile "Заметка": opens quick capture in the app. */
public class NoteTileService extends TileService {
    @Override
    public void onClick() {
        super.onClick();
        try {
            JSONObject event = new JSONObject();
            event.put("action", "quick_note");
            HabitsBridge.appendPendingAction(this, event.toString());
        } catch (Throwable ignored) {}
        try {
            Intent launch = getPackageManager().getLaunchIntentForPackage(getPackageName());
            if (launch != null) {
                launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                startActivityAndCollapse(launch);
            }
        } catch (Throwable ignored) {}
    }
}
