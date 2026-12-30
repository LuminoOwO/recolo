#!/usr/bin/env python3
"""Adds Recolo's own bits to the Android project `tauri android init` generates (it isn't kept in
git): our MainActivity (takes things shared from other apps), reminders (Reminders.kt), the
YouTube player (Tube.kt), voice notes (VoiceActivity.kt, shortcuts.xml), homescreen widgets (Widgets.kt, BoardPicture.kt, res), and what they need in the manifest. Run after `tauri android init`; running it twice changes nothing."""
import pathlib
import shutil
import sys

root = pathlib.Path(__file__).resolve().parent.parent
main = root / "src-tauri/gen/android/app/src/main"
if not main.exists():
    sys.exit("no Android project: run `npx tauri android init` first")

activity = next(main.glob("java/**/MainActivity.kt"), None)
if activity is None:
    sys.exit("MainActivity.kt not found")
shutil.copy(root / "packaging/android/MainActivity.kt", activity)

for f in ("Reminders.kt", "Tube.kt", "VoiceActivity.kt", "Widgets.kt", "BoardPicture.kt"):
    shutil.copy(root / "packaging/android" / f, activity.parent)
(main / "res/drawable").mkdir(parents=True, exist_ok=True)
for f in ("ic_reminder.xml", "ic_voice.xml", "ic_mic.xml"):
    shutil.copy(root / "packaging/android" / f, main / "res/drawable")
(main / "res/xml").mkdir(parents=True, exist_ok=True)
shutil.copy(root / "packaging/android/shortcuts.xml", main / "res/xml")
shutil.copytree(root / "packaging/android/res", main / "res", dirs_exist_ok=True)  # the widgets
(main / "res/values/voice.xml").write_text('<resources><string name="voice_note">Voice note</string></resources>\n')

# Files kept in boards can be handed to other apps (one at a time, when asked to).
paths = main / "res/xml/file_paths.xml"
if "boards" not in (t := paths.read_text()):
    paths.write_text(t.replace("</paths>", '  <files-path name="boards" path="../recolo/boards/" />\n</paths>'))

manifest = main / "AndroidManifest.xml"
xml = manifest.read_text()
SHARE = """
            <!-- Recolo in the share menu: links and text, pictures, videos and other files. -->
            <intent-filter>
                <action android:name="android.intent.action.SEND" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="text/plain" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.SEND" />
                <action android:name="android.intent.action.SEND_MULTIPLE" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="*/*" />
            </intent-filter>"""
if "android.intent.action.SEND" not in xml:
    end = xml.index("</intent-filter>") + len("</intent-filter>")
    xml = xml[:end] + SHARE + xml[end:]
PERMISSIONS = """
    <!-- Reminders and alarms. -->
    <uses-permission android:name="android.permission.POST_NOTIFICATIONS" />
    <uses-permission android:name="android.permission.USE_EXACT_ALARM" />
    <uses-permission android:name="android.permission.SCHEDULE_EXACT_ALARM" android:maxSdkVersion="32" />
    <uses-permission android:name="android.permission.RECEIVE_BOOT_COMPLETED" />
    <uses-permission android:name="android.permission.USE_FULL_SCREEN_INTENT" />
    <uses-permission android:name="android.permission.VIBRATE" />
"""
RECEIVERS = """
        <receiver android:name=".ReminderReceiver" android:exported="false">
            <intent-filter>
                <action android:name="android.intent.action.BOOT_COMPLETED" />
                <action android:name="android.intent.action.MY_PACKAGE_REPLACED" />
                <action android:name="android.intent.action.TIME_SET" />
                <action android:name="android.intent.action.TIMEZONE_CHANGED" />
            </intent-filter>
        </receiver>
        <activity android:name=".AlarmActivity" android:exported="false" android:excludeFromRecents="true"
            android:launchMode="singleInstance" android:taskAffinity="" android:theme="@android:style/Theme.Material.NoActionBar" />
"""
if "POST_NOTIFICATIONS" not in xml:
    end = xml.index(">", xml.index("<manifest")) + 1
    xml = xml[:end] + PERMISSIONS + xml[end:]
    end = xml.index("</activity>") + len("</activity>")
    xml = xml[:end] + RECEIVERS + xml[end:]
VOICE = """
        <activity android:name=".VoiceActivity" android:exported="false" android:excludeFromRecents="true"
            android:taskAffinity="" android:theme="@android:style/Theme.Translucent.NoTitleBar" />
        <!-- Other apps may start it: as the phone's assistant, and to hand in a note. -->
        <activity-alias android:name=".Assistant" android:targetActivity=".VoiceActivity" android:exported="true" android:label="@string/app_name">
            <intent-filter>
                <action android:name="android.intent.action.ASSIST" />
                <category android:name="android.intent.category.DEFAULT" />
            </intent-filter>
            <intent-filter>
                <action android:name="com.google.android.gms.actions.CREATE_NOTE" />
                <category android:name="android.intent.category.DEFAULT" />
                <category android:name="android.intent.category.VOICE" />
                <data android:mimeType="*/*" />
            </intent-filter>
        </activity-alias>
        <service android:name=".VoiceTile" android:exported="true" android:icon="@drawable/ic_mic" android:label="@string/voice_note"
            android:permission="android.permission.BIND_QUICK_SETTINGS_TILE">
            <intent-filter>
                <action android:name="android.service.quicksettings.action.QS_TILE" />
            </intent-filter>
        </service>"""
if ".VoiceActivity" not in xml:
    end = xml.index("</activity>")
    xml = (xml[:end] + '    <meta-data android:name="android.app.shortcuts" android:resource="@xml/shortcuts" />\n        </activity>'
           + VOICE + xml[end + len("</activity>"):])
WIDGETS = "".join(f"""
        <receiver android:name=".{name}Widget" android:exported="false" android:label="@string/widget_{name.lower()}">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
            </intent-filter>
            <meta-data android:name="android.appwidget.provider" android:resource="@xml/widget_{name.lower()}" />
        </receiver>""" for name in ("Board", "Pin", "Add", "Next")) + """
        <receiver android:name=".TickReceiver" android:exported="false" />
        <service android:name=".WidgetRows" android:exported="false" android:permission="android.permission.BIND_REMOTEVIEWS" />
        <service android:name=".WidgetJob" android:exported="false" android:permission="android.permission.BIND_JOB_SERVICE" />
        <!-- The launcher starts it when a widget is added. -->
        <activity android:name=".WidgetSetup" android:exported="true" android:excludeFromRecents="true" android:taskAffinity="" android:theme="@style/WidgetSetup">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_CONFIGURE" />
            </intent-filter>
        </activity>
        <activity android:name=".PictureActivity" android:exported="false" android:excludeFromRecents="true" android:taskAffinity=""
            android:theme="@android:style/Theme.Translucent.NoTitleBar" />"""
if ".WidgetJob" not in xml:
    end = xml.index("</activity>") + len("</activity>")
    xml = xml[:end] + WIDGETS + xml[end:]
if "ACCESS_NETWORK_STATE" not in xml:
    xml = xml.replace("    <!-- Reminders and alarms. -->", '    <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />\n    <!-- Reminders and alarms. -->', 1)
manifest.write_text(xml)
print(f"patched {activity.relative_to(root)} and {manifest.relative_to(root)}")
