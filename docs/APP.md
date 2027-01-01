# The phone app

One app for iPhone and Android, in `mobile/`. It carries a copy of the site's own pages, so a change in `newsmetric/static` reaches the site and both apps. On a phone it adds vibration on touch, the phone's own share menu, and articles that open on top of the app. It is built with [Capacitor](https://capacitorjs.com) 8.

## What it needs

- Node.js 22 or newer
- For iPhone: a Mac with Xcode
- For Android: Java 21 and the Android SDK, either with [Android Studio](https://developer.android.com/studio) or with Homebrew (`openjdk@21` and `android-commandlinetools`)
- A running NewsMetric server. The app has no news of its own

## Try it

1. Start the server so that your phone can reach it. Everyone on the same network can then open it too.

```bash
newsmetric serve --host 0.0.0.0
```

2. Install the parts of the app, once.

```bash
cd mobile && npm install
```

3. For iPhone, this opens Xcode. Press Run there.

```bash
npm run ios
```

For Android, this builds the app, asks which phone or emulator to use, and starts it there.

```bash
npm run android
```

If it cannot find Java or the SDK, say where they are. With Homebrew on an Apple silicon Mac:

```bash
export JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
```

4. The app asks for the address of your server. In the iPhone simulator that is `localhost:8000`, in the Android emulator `10.0.2.2:8000`, and on a real phone the address of your computer, such as `192.168.1.5:8000`. You can change it later in Settings.

Run `npm run sync` after every change in `newsmetric/static`.

## For other people

Build in the address of your public server, so that nobody has to type it:

```bash
NEWSMETRIC_SERVER=https://your-site.example npm run sync
```

Before you put it in a store:

- Most outlets do not allow a public service to use their feeds. See [the terms](TERMS.md).
- Use HTTPS, then remove `android:usesCleartextTraffic` from `mobile/android/app/src/main/AndroidManifest.xml`. It is there so that the app can reach a server on your own network.
- A store needs a developer account, a signing key and a privacy notice.
