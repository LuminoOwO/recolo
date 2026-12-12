#!/usr/bin/env python3
"""Adds Recolo's own bits to the Android project `tauri android init` generates (it isn't kept in
git): our MainActivity (takes things shared from other apps) and the share-menu entries in the
manifest. Run after `tauri android init`; running it twice changes nothing."""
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
    manifest.write_text(xml)
print(f"patched {activity.relative_to(root)} and {manifest.relative_to(root)}")
